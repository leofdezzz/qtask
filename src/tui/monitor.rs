//! How a machine is doing: a summary for the panel, and a whole page with everything.

use std::time::Instant;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::widgets::{
    BOLD, DIM, WARNING, boxed, chart, ends, lines, meter, meter_line, pad, shorten,
};
use crate::lang::Lang;
use crate::system::{
    self, Machine, Machines, PERIOD, Point, Process, Snapshot, bytes, uptime, usage,
};

/// How many measurements each column of a chart stands for.
const ZOOMS: [usize; 3] = [1, 4, 12];

/// What the page is showing.
#[derive(Debug, Clone, Default)]
pub struct MonitorView {
    machine: usize,
    zoom: usize,
    by_memory: bool,
}

impl MonitorView {
    pub fn on_key(&mut self, key: KeyCode, machines: usize) {
        match key {
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => self.machine += 1,
            KeyCode::Left | KeyCode::Char('h') => self.machine += machines.max(1) - 1,
            KeyCode::Char('-') => self.zoom = (self.zoom + 1).min(ZOOMS.len() - 1),
            KeyCode::Char('+') => self.zoom = self.zoom.saturating_sub(1),
            KeyCode::Char('m') => self.by_memory = !self.by_memory,
            _ => {}
        }
        self.machine %= machines.max(1);
    }

    pub fn keys(lang: Lang) -> &'static str {
        lang.pick(
            "1 tasks   ← → machine   + - zoom   m order by memory or CPU   q quit",
            "1 tareas   ← → equipo   + - zoom   m ordenar por memoria o CPU   q salir",
        )
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        area: Rect,
        machines: &Machines,
        now: Instant,
        lang: Lang,
    ) {
        let all: Vec<&Machine> = machines.iter().collect();
        let Some(machine) = all.get(self.machine.min(all.len().saturating_sub(1))) else {
            let text = lang.pick("Measuring…", "Midiendo…");
            frame.render_widget(Span::styled(text, DIM), area);
            return;
        };
        let [header, body] =
            Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]).areas(area);
        self.draw_header(frame, header, &all, machine, now, lang);

        let page = Page {
            machine,
            snapshot: &machine.snapshot,
            zoom: ZOOMS[self.zoom],
            by_memory: self.by_memory,
            lang,
        };
        if area.width >= 100 && area.height >= 34 {
            page.wide(frame, body);
        } else {
            page.narrow(frame, body);
        }
    }

    fn draw_header(
        &self,
        frame: &mut Frame,
        area: Rect,
        all: &[&Machine],
        machine: &Machine,
        now: Instant,
        lang: Lang,
    ) {
        let mut tabs = Line::default();
        for other in all {
            let is_on = std::ptr::eq(*other, machine);
            let style = if is_on { WARNING } else { DIM };
            tabs.push_span(Span::styled(format!(" {} ", other.snapshot.name), style));
        }
        let snapshot = &machine.snapshot;
        let up = lang.pick("on for", "encendido hace");
        let about = format!("{}   {up} {}", snapshot.os, uptime(snapshot.uptime, lang));
        let has_problems = machine.is_silent(now) || machine.problems().next().is_some();
        let summary = machine.summary(now, lang);
        let summary = if has_problems {
            Span::styled(format!(" {summary} "), WARNING)
        } else {
            Span::styled(summary, BOLD)
        };
        let rows = vec![
            ends(tabs, Span::styled(about, DIM), area.width),
            Line::from(summary),
        ];
        lines(frame, area, rows);
    }
}

struct Page<'a> {
    machine: &'a Machine,
    snapshot: &'a Snapshot,
    zoom: usize,
    by_memory: bool,
    lang: Lang,
}

impl Page<'_> {
    fn wide(&self, frame: &mut Frame, area: Rect) {
        // The lists take what they need and the charts all the rest.
        let bottom =
            (area.height * 3 / 10).clamp(7, self.snapshot.processes.len().max(5) as u16 + 2);
        let [cpu, middle, flows, bottom] = Layout::vertical([
            Constraint::Fill(10),
            Constraint::Fill(7),
            Constraint::Fill(8),
            Constraint::Length(bottom),
        ])
        .areas(area);
        let halves =
            |area| Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas::<2>(area);

        let [load, cores] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Max(44)]).areas(cpu);
        self.draw_cpu(frame, load);
        self.draw_cores(frame, cores);

        let [memory, gpu] = halves(middle);
        self.draw_memory(frame, memory);
        if self.snapshot.gpus.is_empty() {
            self.draw_temperature(frame, gpu);
        } else {
            self.draw_gpus(frame, gpu);
        }

        let [network, disk] = halves(flows);
        let (down, up) = self.lang.pick(("Down", "Up"), ("Baja", "Sube"));
        let title = self.lang.pick("Network", "Red");
        self.draw_flow(
            frame,
            network,
            title,
            (down, self.snapshot.down, |point| point.5),
            (up, self.snapshot.up, |point| point.6),
        );
        let (read, written) = self.lang.pick(("Read", "Write"), ("Lee", "Escribe"));
        let title = self.lang.pick("Disk activity", "Actividad del disco");
        self.draw_flow(
            frame,
            disk,
            title,
            (read, self.snapshot.read, |point| point.7),
            (written, self.snapshot.written, |point| point.8),
        );

        let [processes, side] = halves(bottom);
        self.draw_processes(frame, processes);
        let disks = self.snapshot.disks.len().max(1) as u16;
        let [disks, episodes] =
            Layout::vertical([Constraint::Max(disks + 2), Constraint::Min(3)]).areas(side);
        self.draw_disks(frame, disks);
        self.draw_episodes(frame, episodes);
    }

    /// One column with the essentials.
    fn narrow(&self, frame: &mut Frame, area: Rect) {
        let [cpu, numbers, processes] = Layout::vertical([
            Constraint::Max(8),
            Constraint::Length(6),
            Constraint::Min(0),
        ])
        .areas(area);
        self.draw_cpu(frame, cpu);
        let inner = boxed(frame, numbers, self.lang.pick("Load", "Carga"));
        let rows = load_lines(self.snapshot, inner.width, self.lang);
        lines(frame, inner, rows);
        if processes.height > 2 {
            self.draw_processes(frame, processes);
        }
    }

    /// The values of a figure over time, one for each column, joining several if zoomed out.
    fn values(
        &self,
        read: impl Fn(&Point) -> Option<f64>,
    ) -> impl DoubleEndedIterator<Item = Option<u64>> {
        let points: Vec<_> = self.machine.history.iter().collect();
        let columns: Vec<_> = points
            .rchunks(self.zoom)
            .rev()
            .map(|chunk| {
                let values: Vec<f64> = chunk.iter().filter_map(|point| read(point)).collect();
                let count = values.len();
                (count > 0).then(|| (values.iter().sum::<f64>() / count as f64).round() as u64)
            })
            .collect();
        columns.into_iter()
    }

    /// `last 3 min`
    fn span(&self, width: u16) -> String {
        let seconds = u64::from(width) * self.zoom as u64 * PERIOD.as_secs();
        let minutes = (seconds + 30) / 60;
        self.lang.pick(
            format!("last {minutes} min"),
            format!("últimos {minutes} min"),
        )
    }

    fn draw_cpu(&self, frame: &mut Frame, area: Rect) {
        let snapshot = self.snapshot;
        let title = self.lang.pick("Processor", "Procesador");
        let inner = boxed(frame, area, title);
        let [head, plot] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
        let mut left = vec![percent(snapshot.cpu)];
        if let Some(celsius) = snapshot.temperature {
            left.push(Span::raw(format!("   {celsius:.0} °C")));
        }
        if snapshot.frequency > 0 {
            let ghz = format!("{:.1} GHz", snapshot.frequency as f64 / 1000.0);
            left.push(Span::raw(format!(
                "   {}",
                self.lang.pick(ghz.clone(), ghz.replace('.', ","))
            )));
        }
        let span = Span::styled(self.span(plot.width), DIM);
        frame.render_widget(ends(left, span, head.width), head);
        chart(frame, plot, self.values(|point| Some(point.1.into())), 100);
    }

    fn draw_cores(&self, frame: &mut Frame, area: Rect) {
        let cores = &self.snapshot.cores;
        let name = shorten(
            &self.snapshot.processor,
            usize::from(area.width.saturating_sub(4)),
        );
        let inner = boxed(frame, area, name);
        let columns = cores
            .len()
            .div_ceil(usize::from(inner.height).max(1))
            .max(1);
        let rows = cores.len().div_ceil(columns).max(1);
        let width = usize::from(inner.width) / columns;
        let bar = width.saturating_sub(3 + 5 + 1);
        let rows = (0..rows).map(|row| {
            let mut line = Line::default();
            for (index, load) in cores.iter().enumerate().skip(row).step_by(rows) {
                line.push_span(Span::styled(format!("{index:>2} "), DIM));
                line.extend(meter(*load, bar as u16));
                line.push_span(format!("{load:>4.0}  "));
            }
            line
        });
        lines(frame, inner, rows.collect());
    }

    fn draw_memory(&self, frame: &mut Frame, area: Rect) {
        let snapshot = self.snapshot;
        let inner = boxed(frame, area, self.lang.pick("Memory", "Memoria"));
        let [head, plot] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
        let left = vec![
            percent(snapshot.memory.percent()),
            Span::raw(format!("   {}", usage(snapshot.memory, self.lang))),
        ];
        let swap = match snapshot.swap.used {
            0 => String::new(),
            used => format!("swap {}", bytes(used, self.lang)),
        };
        frame.render_widget(ends(left, Span::styled(swap, DIM), head.width), head);
        chart(frame, plot, self.values(|point| Some(point.2.into())), 100);
    }

    fn draw_temperature(&self, frame: &mut Frame, area: Rect) {
        let inner = boxed(frame, area, self.lang.pick("Temperature", "Temperatura"));
        let Some(celsius) = self.snapshot.temperature else {
            let text = self
                .lang
                .pick("This machine does not tell it", "Este equipo no la da");
            frame.render_widget(Span::styled(text, DIM), inner);
            return;
        };
        let [head, plot] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
        let hottest = self.machine.history.iter().filter_map(|point| point.4);
        let hottest = hottest.reduce(f32::max).unwrap_or(celsius);
        let peak = self.lang.pick("peak", "máxima");
        let left = Span::styled(format!("{celsius:.0} °C"), BOLD);
        let right = Span::styled(format!("{peak} {hottest:.0} °C"), DIM);
        frame.render_widget(ends(left, right, head.width), head);
        chart(
            frame,
            plot,
            self.values(|point| point.4.map(Into::into)),
            110,
        );
    }

    fn draw_gpus(&self, frame: &mut Frame, area: Rect) {
        let gpus = &self.snapshot.gpus;
        let title = gpus
            .iter()
            .map(|gpu| gpu.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let inner = boxed(frame, area, title);
        let count = gpus.len() as u16;
        let [head, plot] =
            Layout::vertical([Constraint::Length(count), Constraint::Fill(1)]).areas(inner);
        let rows = gpus.iter().map(|gpu| {
            let mut left = vec![percent(gpu.percent)];
            if gpu.memory.total > 0 {
                left.push(Span::raw(format!("   {}", usage(gpu.memory, self.lang))));
            }
            if let Some(celsius) = gpu.temperature {
                left.push(Span::raw(format!("   {celsius:.0} °C")));
            }
            let watts = gpu
                .power
                .map_or(String::new(), |watts| format!("{watts:.0} W"));
            ends(left, Span::styled(watts, DIM), head.width)
        });
        lines(frame, head, rows.collect());
        chart(
            frame,
            plot,
            self.values(|point| point.3.map(Into::into)),
            100,
        );
    }

    /// Two figures that share the scale, one above the other.
    fn draw_flow(
        &self,
        frame: &mut Frame,
        area: Rect,
        title: &str,
        first: (&str, u64, fn(&Point) -> u64),
        second: (&str, u64, fn(&Point) -> u64),
    ) {
        /// Below this, the smallest traffic would fill the chart.
        const LOWEST_SCALE: u64 = 100 * 1024;
        let width = area.width.saturating_sub(4);
        let shown = usize::from(width) * self.zoom;
        let peak = self
            .machine
            .history
            .iter()
            .rev()
            .take(shown)
            .map(|point| first.2(point).max(second.2(point)))
            .max()
            .unwrap_or(0)
            .max(LOWEST_SCALE);
        let inner = boxed(frame, area, title.to_owned());
        let halves = Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)]).areas::<2>(inner);
        for (index, ((name, now, read), area)) in
            [first, second].into_iter().zip(halves).enumerate()
        {
            let [head, plot] =
                Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
            let left = vec![
                Span::raw(format!("{name} ")),
                Span::styled(format!("{}/s", bytes(now, self.lang)), BOLD),
            ];
            let top = self.lang.pick("top", "tope");
            let scale = match index {
                0 => format!("{top} {}/s", bytes(peak, self.lang)),
                _ => String::new(),
            };
            frame.render_widget(ends(left, Span::styled(scale, DIM), head.width), head);
            chart(
                frame,
                plot,
                self.values(|point| Some(read(point) as f64)),
                peak,
            );
        }
    }

    fn draw_disks(&self, frame: &mut Frame, area: Rect) {
        let inner = boxed(frame, area, self.lang.pick("Space", "Espacio"));
        let free = self.lang.pick("free", "libres");
        let mounts = self.snapshot.disks.iter().map(|disk| disk.mount.width());
        let longest = mounts.max().unwrap_or(0).min(20);
        let rows = self.snapshot.disks.iter().map(|disk| {
            let left = disk.space.total - disk.space.used.min(disk.space.total);
            let detail = format!("{} {free}", bytes(left, self.lang));
            let label = pad(&disk.mount, longest) + " ";
            meter_line(&label, disk.space.percent(), &detail, inner.width)
        });
        lines(frame, inner, rows.collect());
    }

    fn draw_processes(&self, frame: &mut Frame, area: Rect) {
        let (title, top) = if self.by_memory {
            let title = self
                .lang
                .pick("Processes by memory", "Procesos por memoria");
            (title, self.snapshot.top_by_memory())
        } else {
            let title = self.lang.pick("Processes by CPU", "Procesos por CPU");
            (title, self.snapshot.top_by_cpu())
        };
        let inner = boxed(frame, area, title);
        lines(frame, inner, process_lines(&top, inner, self.lang));
    }

    fn draw_episodes(&self, frame: &mut Frame, area: Rect) {
        let inner = boxed(frame, area, self.lang.pick("Warnings", "Avisos"));
        if self.machine.episodes.is_empty() {
            let text = self.lang.pick("None so far", "Ninguno por ahora");
            frame.render_widget(Span::styled(text, DIM), inner);
            return;
        }
        let rows = self.machine.episodes.iter().map(|episode| {
            let start = episode.started.format("%H:%M");
            let text = format!(
                "{}  {}",
                episode.title(self.lang),
                episode.detail(self.lang)
            );
            match episode.ended {
                None => Line::from(vec![
                    Span::styled(format!("{start}  "), BOLD),
                    Span::styled(format!(" {text} "), WARNING),
                ]),
                Some(end) => {
                    let until = self.lang.pick("until", "hasta");
                    Line::styled(
                        format!("{start}  {text}  {until} {}", end.format("%H:%M")),
                        DIM,
                    )
                }
            }
        });
        lines(frame, inner, rows.collect());
    }
}

/// The box of the panel for one machine.
pub fn draw_summary(frame: &mut Frame, area: Rect, machine: &Machine, now: Instant, lang: Lang) {
    let snapshot = &machine.snapshot;
    let inner = boxed(frame, area, snapshot.name.clone());
    if machine.is_silent(now) {
        let text = format!(" {} ", machine.summary(now, lang));
        frame.render_widget(Span::styled(text, WARNING), inner);
        return;
    }
    let mut rows = Vec::new();
    if machine.problems().next().is_some() {
        rows.push(Line::styled(
            format!(" {} ", machine.summary(now, lang)),
            WARNING,
        ));
    }
    rows.extend(load_lines(snapshot, inner.width, lang));

    let numbers = rows.len() as u16;
    let count = snapshot.processes.len() as u16;
    let processes = (inner.height.saturating_sub(numbers) / 3).clamp(4, count.max(4));
    // Too little room: better the numbers alone than everything squeezed.
    if inner.height < numbers + 1 + 1 + 3 + 1 + processes {
        lines(frame, inner, rows);
        return;
    }
    let [top, _, caption, plot, _, list] = Layout::vertical([
        Constraint::Length(numbers),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(processes),
    ])
    .areas(inner);
    lines(frame, top, rows);
    let minutes = (u64::from(plot.width) * PERIOD.as_secs() + 30) / 60;
    let text = lang.pick(
        format!("CPU, last {minutes} min"),
        format!("CPU, últimos {minutes} min"),
    );
    frame.render_widget(Span::styled(text, DIM), caption);
    let history = machine
        .history
        .iter()
        .map(|point| Some(point.1.round() as u64));
    chart(frame, plot, history, 100);
    lines(
        frame,
        list,
        process_lines(&snapshot.top_by_cpu(), list, lang),
    );
}

/// Processor, memory, graphics card and traffic, in one line each.
pub fn load_lines(snapshot: &Snapshot, width: u16, lang: Lang) -> Vec<Line<'static>> {
    let celsius =
        |value: Option<f32>| value.map_or(String::new(), |value| format!("{value:.0} °C"));
    let mut rows = vec![
        meter_line("CPU", snapshot.cpu, &celsius(snapshot.temperature), width),
        meter_line(
            lang.pick("Memory", "Memoria"),
            snapshot.memory.percent(),
            &usage(snapshot.memory, lang),
            width,
        ),
    ];
    if let Some(gpu) = snapshot.gpus.first() {
        rows.push(meter_line(
            "GPU",
            gpu.percent,
            &celsius(gpu.temperature),
            width,
        ));
    }
    rows.push(Line::from(format!(
        "{:<9}↓ {}/s   ↑ {}/s",
        lang.pick("Network", "Red"),
        system::bytes(snapshot.down, lang),
        system::bytes(snapshot.up, lang)
    )));
    rows
}

fn process_lines(top: &[&Process], area: Rect, lang: Lang) -> Vec<Line<'static>> {
    let room = usize::from(area.width).saturating_sub(8 + 10);
    top.iter()
        .take(usize::from(area.height))
        .map(|process| {
            let name = match process.count {
                0 | 1 => process.name.clone(),
                count => format!("{} ({count})", process.name),
            };
            Line::from(vec![
                Span::raw(pad(&name, room)),
                Span::styled(format!("{:>6.0} %", process.cpu), BOLD),
                Span::styled(format!("{:>10}", bytes(process.memory, lang)), DIM),
            ])
        })
        .collect()
}

fn percent(value: f32) -> Span<'static> {
    Span::styled(
        format!("{value:.0} %"),
        if value >= 90.0 { WARNING } else { BOLD },
    )
}
