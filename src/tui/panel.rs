//! `qtask panel`: a screen to leave open next to the one you work on. It has to be read from a
//! distance and at a glance.

use std::io::Write;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{DateTime, Local, Timelike};
use qrcode::{EcLevel, QrCode};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use super::input::Input;
use super::monitor::{self, MonitorView};
use super::tasks::{self, Notice, TaskList};
use super::widgets::{ACCENT, BOLD, DIM, WARNING, big, boxed, ends, lines, meter, popup, shorten};
use crate::awake::Awake;
use crate::config::{Config, Saved};
use crate::focus::Phase;
use crate::lang::Lang;
use crate::shared::{Shared, State};
use crate::store::Store;
use crate::task::Filter;
use crate::web::{self, Reach, Server};

const FRAME: Duration = Duration::from_millis(250);
const AWAKE_RETRY: Duration = Duration::from_secs(60);
const LOW_BATTERY: u8 = 20;

#[derive(Debug, Default)]
enum Mode {
    #[default]
    Normal,
    Note(Input),
    City(Input),
    Connect,
    Help,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Day,
    System,
}

struct Panel {
    shared: Shared,
    tasks: TaskList,
    page: Page,
    monitor: MonitorView,
    mode: Mode,
    lang: Lang,
    server: Option<Server>,
    awake: Option<Awake>,
    awake_retry: Instant,
}

pub fn run(db: &Path) -> Result<()> {
    let config = Config::load_with_key()?;
    let lang = config.lang();
    let filter = Filter {
        done: Some(false),
        ..Filter::default()
    };
    let tasks = TaskList::new(Store::open(db)?, filter, lang, Local::now().naive_local())?;
    let is_open = config.web.enabled;
    let shared = Shared::new(State::new(config, Saved::load()), db.to_owned());
    let mut panel = Panel::new(shared.clone(), tasks, lang);

    super::in_terminal("panel", |terminal| {
        if is_open {
            panel.start_server();
        }
        shared.watch()?;
        shared.watch_outside();
        loop {
            if shared.tick() {
                // A bell in the terminal, besides the notification.
                print!("\x07");
                std::io::stdout().flush()?;
            }
            let now = Local::now();
            panel.tasks.refresh(now.naive_local());
            panel.update_awake();
            terminal.draw(|frame| panel.draw(frame, now, Instant::now()))?;
            if let Some(key) = super::next_key(FRAME)?
                && panel.on_key(key)
            {
                break;
            }
        }
        if let Some(awake) = panel.awake.take() {
            awake.stop();
        }
        Ok(())
    })
}

impl Panel {
    fn new(shared: Shared, tasks: TaskList, lang: Lang) -> Self {
        Self {
            shared,
            tasks,
            page: Page::default(),
            monitor: MonitorView::default(),
            mode: Mode::Normal,
            lang,
            server: None,
            awake: None,
            awake_retry: Instant::now(),
        }
    }

    /// Returns whether to quit.
    fn on_key(&mut self, key: KeyEvent) -> bool {
        if super::is_ctrl_c(key) {
            return true;
        }
        match std::mem::take(&mut self.mode) {
            Mode::Normal if self.tasks.is_typing() => self.tasks_key(key),
            Mode::Normal => return self.on_normal_key(key),
            Mode::Help => {}
            Mode::Connect if key.code == KeyCode::Enter => {
                self.toggle_server();
                self.mode = Mode::Connect;
            }
            Mode::Connect => {}
            Mode::Note(mut input) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    let mut state = self.shared.lock();
                    if let Err(error) = state.set_note(input.text()) {
                        state.say(format!("{error:#}"));
                    }
                }
                _ => {
                    input.on_key(key);
                    self.mode = Mode::Note(input);
                }
            },
            Mode::City(mut input) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => self.find_city(input.text().trim().to_owned()),
                _ => {
                    input.on_key(key);
                    self.mode = Mode::City(input);
                }
            },
        }
        false
    }

    fn on_normal_key(&mut self, key: KeyEvent) -> bool {
        let now = Instant::now();
        match key.code {
            KeyCode::Char('q') => return true,
            KeyCode::Char('1') => self.page = Page::Day,
            KeyCode::Char('2') => self.page = Page::System,
            KeyCode::Char('f') => {
                let title = self.tasks.selected().map(|task| task.title.clone());
                let focus = &mut self.shared.lock().focus;
                let is_new =
                    focus.phase == Phase::Work && !focus.is_running() && !focus.is_paused();
                match title {
                    Some(title) if is_new => focus.start_task(title, now),
                    _ => focus.toggle(now),
                }
            }
            KeyCode::Char('F') => self.shared.lock().focus.skip(now),
            KeyCode::Char('S') => self.shared.lock().focus.stop(),
            KeyCode::Char('n') => {
                let note = self.shared.lock().saved.note.replace('\n', " ");
                self.mode = Mode::Note(Input::new(note));
            }
            KeyCode::Char('c') => self.mode = Mode::City(Input::default()),
            KeyCode::Char('r') => self.mode = Mode::Connect,
            KeyCode::Char('z') => self.toggle_awake(),
            KeyCode::Char('?') => self.mode = Mode::Help,
            code if self.page == Page::System => {
                let count = self.shared.lock().machines.iter().count();
                self.monitor.on_key(code, count);
            }
            _ => self.tasks_key(key),
        }
        false
    }

    fn tasks_key(&mut self, key: KeyEvent) {
        self.tasks.on_key(key, Local::now().naive_local());
        if let Some(Notice::Info(text) | Notice::Error(text)) = self.tasks.notice() {
            self.shared.lock().say(text);
        }
    }

    fn find_city(&self, name: String) {
        if name.is_empty() {
            return;
        }
        let (shared, lang) = (self.shared.clone(), self.lang);
        shared
            .lock()
            .say(lang.pick(format!("Looking for {name}…"), format!("Buscando {name}…")));
        thread::spawn(move || {
            let message = match shared.set_place(&name) {
                Ok(name) => lang.pick(
                    format!("The weather is now the one of {name}"),
                    format!("El tiempo es ahora el de {name}"),
                ),
                Err(error) => format!("{error:#}"),
            };
            shared.lock().say(message);
        });
    }

    /// On battery the laptop goes to sleep as usual.
    fn update_awake(&mut self) {
        let wanted = {
            let state = self.shared.lock();
            state.config.panel.keep_awake && state.power.plugged
        };
        if !wanted {
            if let Some(awake) = self.awake.take() {
                awake.stop();
            }
        } else if self.awake.is_none() && Instant::now() >= self.awake_retry {
            let reason = self
                .lang
                .pick("The panel is in sight", "El panel está a la vista");
            match Awake::start(reason) {
                Ok(awake) => self.awake = Some(awake),
                // It says so at the bottom.
                Err(_) => self.awake_retry = Instant::now() + AWAKE_RETRY,
            }
        }
    }

    fn toggle_awake(&mut self) {
        let mut state = self.shared.lock();
        let keep = !state.config.panel.keep_awake;
        state.config.panel.keep_awake = keep;
        let message = if keep {
            self.lang.pick(
                "The screen stays on while plugged in",
                "La pantalla no se apagará mientras esté enchufado",
            )
        } else {
            self.lang.pick(
                "The screen turns off and locks as usual",
                "La pantalla se apagará y se bloqueará como siempre",
            )
        };
        state.say(message);
        if let Err(error) = state.config.save() {
            state.say(format!("{error:#}"));
        }
        drop(state);
        self.awake_retry = Instant::now();
    }

    fn toggle_server(&mut self) {
        if self.server.take().is_none() {
            self.start_server();
        }
        let mut state = self.shared.lock();
        state.config.web.enabled = self.server.is_some();
        if let Err(error) = state.config.save() {
            state.say(format!("{error:#}"));
        }
    }

    fn start_server(&mut self) {
        let port = self.shared.lock().config.web.port;
        match Server::start(Reach::Network, port, &self.shared) {
            Ok(server) => self.server = Some(server),
            Err(error) => self.shared.lock().say(format!("{error:#}")),
        }
    }

    /// Where the other devices find the page, while they can.
    fn address(&self, state: &State) -> Option<String> {
        let port = self.server.as_ref()?.port();
        let host = web::local_ip().map_or_else(
            || self.lang.pick("no-network", "sin-red").to_owned(),
            |ip| ip.to_string(),
        );
        Some(web::address(&host, port, &state.config.web.key))
    }

    // Drawing

    fn draw(&self, frame: &mut Frame, today: DateTime<Local>, now: Instant) {
        let state = self.shared.lock();
        let [body, footer] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
        match self.page {
            Page::System => self
                .monitor
                .draw(frame, body, &state.machines, now, self.lang),
            Page::Day if body.width >= 100 && body.height >= 26 => {
                self.draw_wide(frame, body, &state, today, now);
            }
            Page::Day => self.draw_narrow(frame, body, &state, today, now),
        }
        self.draw_footer(frame, footer, &state, now);

        match &self.mode {
            Mode::Normal => {}
            Mode::Note(input) => {
                let hint = self.lang.pick(
                    "Empty removes it. For several lines, use the web page.",
                    "Vacía la quita. Para varias líneas, usa la página web.",
                );
                draw_input(frame, self.lang.pick("Note", "Nota"), hint, input);
            }
            Mode::City(input) => {
                let hint = self.lang.pick(
                    "The forecast comes from open-meteo.com",
                    "La previsión es de open-meteo.com",
                );
                draw_input(frame, self.lang.pick("City", "Ciudad"), hint, input);
            }
            Mode::Connect => self.draw_connect(frame, &state),
            Mode::Help => draw_help(frame, self.lang),
        }
    }

    fn draw_wide(
        &self,
        frame: &mut Frame,
        area: Rect,
        state: &State,
        today: DateTime<Local>,
        now: Instant,
    ) {
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(56), Constraint::Percentage(44)])
                .areas(area);
        let scale = if left.width >= 76 && area.height >= 40 {
            2
        } else {
            1
        };
        let [clock, tasks, note] = Layout::vertical([
            Constraint::Length(clock_height(state, scale)),
            Constraint::Min(5),
            Constraint::Length(note_height(state, left.width)),
        ])
        .areas(left);
        self.draw_clock(frame, clock, state, today, scale);
        self.draw_tasks(frame, tasks, today);
        self.draw_note(frame, note, state);

        let [focus, main, laptop] = Layout::vertical([
            Constraint::Length(10),
            Constraint::Min(5),
            Constraint::Length(6),
        ])
        .areas(right);
        self.draw_focus(frame, focus, state, now);
        self.draw_main_machine(frame, main, state, now);
        self.draw_here(frame, laptop, state);
    }

    /// One column. What does not fit is left out, starting with the least urgent.
    fn draw_narrow(
        &self,
        frame: &mut Frame,
        area: Rect,
        state: &State,
        today: DateTime<Local>,
        now: Instant,
    ) {
        // The tasks need some room, and more while adding one.
        let mut left = area
            .height
            .saturating_sub(if self.tasks.is_typing() { 10 } else { 6 });
        let mut take = |height: u16| {
            let fits = height <= left;
            left -= if fits { height } else { 0 };
            if fits { height } else { 0 }
        };
        let clock = take(clock_height(state, 1));
        let focus = take(10);
        let here = take(6);
        let main = take(7);
        let note = take(note_height(state, area.width));
        let [clock, focus, tasks, note, main, here] = Layout::vertical([
            Constraint::Length(clock),
            Constraint::Length(focus),
            Constraint::Min(0),
            Constraint::Length(note),
            Constraint::Length(main),
            Constraint::Length(here),
        ])
        .areas(area);
        self.draw_clock(frame, clock, state, today, 1);
        self.draw_focus(frame, focus, state, now);
        self.draw_tasks(frame, tasks, today);
        self.draw_note(frame, note, state);
        self.draw_main_machine(frame, main, state, now);
        self.draw_here(frame, here, state);
    }

    fn draw_clock(
        &self,
        frame: &mut Frame,
        area: Rect,
        state: &State,
        today: DateTime<Local>,
        scale: u16,
    ) {
        let inner = boxed(frame, area, "");
        let time = format!("{:02}:{:02}", today.hour(), today.minute());
        let mut rows = big(&time, scale, Style::new().fg(ACCENT));
        rows.push(Line::default());
        rows.push(Line::styled(self.lang.long_date(today.date_naive()), BOLD));
        rows.push(Line::default());
        rows.extend(self.weather_lines(state));
        lines(frame, inner, rows);
    }

    fn weather_lines(&self, state: &State) -> Vec<Line<'static>> {
        let lang = self.lang;
        let Some(place) = &state.config.weather else {
            let text = lang.pick(
                "Press c and type your city to see the weather",
                "Pulsa c y escribe tu ciudad para ver el tiempo",
            );
            return vec![Line::styled(text, DIM)];
        };
        let Some(weather) = &state.weather else {
            let text = match &state.weather_error {
                Some(error) => format!("{}: {error}", place.name),
                None => format!("{}…", place.name),
            };
            return vec![Line::styled(text, DIM)];
        };

        let mut now = vec![
            Span::raw(format!("{}  ", place.name)),
            Span::styled(degrees(weather.temperature), BOLD),
            Span::raw(format!("  {}", weather.sky(lang))),
        ];
        if (weather.temperature - weather.feels_like).abs() >= 2.0 {
            let feels = lang.pick("feels like", "sensación de");
            let text = format!("  {feels} {}", degrees(weather.feels_like));
            now.push(Span::styled(text, DIM));
        }
        if state.weather_error.is_some() {
            let text = lang.pick("  (not up to date)", "  (sin actualizar)");
            now.push(Span::styled(text, DIM));
        }
        let hours = weather
            .hours
            .iter()
            .step_by(3)
            .skip(1)
            .map(|hour| format!("{}:00 {}", hour.hour, degrees(hour.temperature)))
            .collect::<Vec<_>>()
            .join("   ");
        let to = lang.pick("to", "a");
        let range = |(min, max)| format!("{} {to} {}", degrees(min), degrees(max));
        let (today, tomorrow) = lang.pick(("Today", "Tomorrow"), ("Hoy", "Mañana"));
        let days = format!(
            "{today} {}   {tomorrow} {}",
            range(weather.today),
            range(weather.tomorrow)
        );
        let rain = if weather.rain_is_likely() { BOLD } else { DIM };
        vec![
            Line::from(now),
            Line::styled(weather.rain(lang), rain),
            Line::styled(hours, DIM),
            Line::styled(days, DIM),
        ]
    }

    fn draw_focus(&self, frame: &mut Frame, area: Rect, state: &State, now: Instant) {
        let lang = self.lang;
        let focus = &state.focus;
        let title = match (focus.phase, &focus.task) {
            (Phase::Work, Some(task)) => shorten(task, usize::from(area.width.saturating_sub(4))),
            (Phase::Work, None) => lang.pick("Focus", "Foco").to_owned(),
            (Phase::Rest, _) => lang.pick("Break", "Descanso").to_owned(),
            (Phase::LongRest, _) => lang.pick("Long break", "Descanso largo").to_owned(),
        };
        let inner = boxed(frame, area, title);
        let left = focus.left(now);
        // Rounded up, so it starts at 25:00 and ends at 00:00.
        let seconds = left.as_millis().div_ceil(1000);
        let digits = if focus.is_running() {
            Style::new().fg(ACCENT)
        } else {
            DIM
        };
        let time = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        let mut rows = big(&time, 1, digits);
        rows.push(Line::default());
        let elapsed = 1.0 - left.as_secs_f32() / focus.length().as_secs_f32();
        rows.push(Line::from(meter(elapsed * 100.0, inner.width)));

        let hint = if focus.calling {
            let text = lang.pick(
                "The break is over: f to go on",
                "Se acabó el descanso: f para seguir",
            );
            Span::styled(format!(" {text} "), WARNING)
        } else if focus.is_paused() {
            Span::styled(lang.pick(" Paused ", " En pausa "), WARNING)
        } else if !focus.is_running() {
            Span::styled(lang.pick("f to start", "f para empezar"), DIM)
        } else {
            Span::default()
        };
        let time = duration(focus.worked());
        let count = match focus.done {
            0 => String::new(),
            1 => lang.pick(
                format!("1 round today, {time}"),
                format!("1 foco hoy, {time}"),
            ),
            done => lang.pick(
                format!("{done} rounds today, {time}"),
                format!("{done} focos hoy, {time}"),
            ),
        };
        rows.push(ends(hint, Span::raw(count), inner.width));
        lines(frame, inner, rows);
    }

    fn draw_tasks(&self, frame: &mut Frame, area: Rect, today: DateTime<Local>) {
        let mut title = Line::from(self.lang.pick("Tasks", "Tareas"));
        match self.tasks.len() {
            0 => {}
            count => title.push_span(format!(" ({count})")),
        }
        let header = self.tasks.header(false);
        if header.width() > 0 {
            title.push_span("  ");
            title.extend(header);
        }
        let inner = boxed(frame, area, title);
        self.tasks.draw(frame, inner, today.naive_local());
    }

    fn draw_note(&self, frame: &mut Frame, area: Rect, state: &State) {
        if area.height == 0 {
            return;
        }
        let inner = boxed(frame, area, self.lang.pick("Note", "Nota"));
        let note = Paragraph::new(state.saved.note.as_str()).wrap(Wrap { trim: false });
        frame.render_widget(note, inner);
    }

    /// The first machine that is connected, or how to connect one.
    fn draw_main_machine(&self, frame: &mut Frame, area: Rect, state: &State, now: Instant) {
        let remote = state.machines.iter().find(|machine| !machine.is_local);
        if let Some(machine) = remote {
            monitor::draw_summary(frame, area, machine, now, self.lang);
            return;
        }
        let inner = boxed(frame, area, self.lang.pick("Your PC", "Tu PC"));
        let lang = self.lang;
        let rows = match self.address(state) {
            None => vec![
                Line::from(lang.pick("Press r to connect your PC", "Pulsa r para conectar tu PC")),
                Line::styled(
                    lang.pick(
                        "You will manage this panel from its browser, and see here how it is doing.",
                        "Manejarás este panel desde su navegador y verás aquí cómo va.",
                    ),
                    DIM,
                ),
            ],
            Some(address) => vec![
                Line::from(lang.pick("Open this in your PC:", "Abre esto en tu PC:")),
                Line::styled(address.clone(), BOLD),
                Line::default(),
                Line::styled(
                    lang.pick("To see here how it is doing, run in it:", "Para ver aquí cómo va, ejecuta en él:"),
                    DIM,
                ),
                Line::from(format!("qtask connect \"{address}\" --install")),
            ],
        };
        frame.render_widget(Paragraph::new(rows).wrap(Wrap { trim: true }), inner);
    }

    /// The machine that runs the panel.
    fn draw_here(&self, frame: &mut Frame, area: Rect, state: &State) {
        let lang = self.lang;
        let inner = boxed(frame, area, lang.pick("This machine", "Este equipo"));
        let Some(machine) = state.machines.iter().find(|machine| machine.is_local) else {
            return;
        };
        let mut rows = monitor::load_lines(&machine.snapshot, inner.width, lang);
        rows.truncate(usize::from(inner.height.saturating_sub(1)));

        let battery = state.power.battery.map_or_else(Span::default, |percent| {
            let name = lang.pick("Battery", "Batería");
            if state.power.plugged {
                let plugged = lang.pick("plugged in", "enchufado");
                Span::raw(format!("{name} {percent} %, {plugged}"))
            } else if percent <= LOW_BATTERY {
                let plug = lang.pick("plug me in", "enchúfame");
                Span::styled(format!(" {name} {percent} %: {plug} "), WARNING)
            } else {
                Span::raw(format!("{name} {percent} %"))
            }
        });
        let internet = match state.latency {
            None => Span::default(),
            Some(None) => Span::styled(lang.pick(" No internet ", " Sin internet "), WARNING),
            Some(Some(time)) => Span::raw(format!("Internet {} ms", time.as_millis())),
        };
        rows.push(ends(battery, internet, inner.width));
        lines(frame, inner, rows);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect, state: &State, now: Instant) {
        let lang = self.lang;
        let left = match (state.message(now), self.page) {
            (Some(message), _) => Span::styled(format!(" {message} "), WARNING),
            (None, Page::System) => Span::styled(format!(" {}", MonitorView::keys(lang)), DIM),
            (None, Page::Day) => Span::styled(
                lang.pick(
                    " a add   space done   e edit   u undo   f focus   n note   2 system   r connect   ? help   q quit",
                    " a añadir   espacio hecha   e editar   u deshacer   f foco   n nota   2 sistema   r conectar   ? ayuda   q salir",
                ),
                DIM,
            ),
        };
        let right = if self.awake.is_some() {
            lang.pick("screen always on ", "pantalla siempre encendida ")
        } else {
            ""
        };
        frame.render_widget(ends(left, Span::styled(right, DIM), area.width), area);
    }

    fn draw_connect(&self, frame: &mut Frame, state: &State) {
        let lang = self.lang;
        let title = lang.pick("Connect your PC", "Conectar tu PC");
        let Some(address) = self.address(state) else {
            let inner = popup(frame, title, 76, 9);
            let rows = vec![
                Line::from(lang.pick("Off. Press Enter to turn it on.", "Apagado. Pulsa Intro para encenderlo.")),
                Line::default(),
                Line::from(lang.pick(
                    "It opens a page in your network, to manage the tasks, the focus and the note from another device, and lets your PC send how it is doing. It needs the key, but nothing is encrypted: use it in networks you trust.",
                    "Abre una página en tu red para manejar las tareas, el foco y la nota desde otro dispositivo, y permite que tu PC envíe cómo va. Hace falta la clave, pero va sin cifrar: úsalo en redes de confianza.",
                )),
            ];
            frame.render_widget(Paragraph::new(rows).wrap(Wrap { trim: true }), inner);
            return;
        };

        let port = self.server.as_ref().map_or(0, Server::port);
        let network = web::local_ip()
            .and_then(|ip| {
                ip.to_string()
                    .rsplit_once('.')
                    .map(|(net, _)| net.to_owned())
            })
            .map_or_else(|| "any".to_owned(), |net| format!("{net}.0/24"));
        let mut rows = vec![
            Line::from(lang.pick("In the browser of your PC:", "En el navegador de tu PC:")),
            Line::styled(address.clone(), Style::new().fg(ACCENT).bold()),
            Line::default(),
            Line::from(lang.pick(
                "To see here how it is doing, run in it:",
                "Para ver aquí cómo va, ejecuta en él:",
            )),
            Line::styled(format!("qtask connect \"{address}\" --install"), BOLD),
        ];
        if cfg!(target_os = "linux") {
            rows.push(Line::default());
            rows.push(Line::from(lang.pick(
                "If it does not connect, open the port here:",
                "Si no conecta, abre aquí el puerto:",
            )));
            let command = format!("sudo ufw allow from {network} to any port {port} proto tcp");
            rows.push(Line::styled(command, BOLD));
        }
        rows.push(Line::default());
        rows.push(Line::styled(
            lang.pick(
                "Enter turns it off. Any other key closes this.",
                "Intro lo apaga. Otra tecla cierra.",
            ),
            DIM,
        ));

        // With the camera of a phone there is nothing to type.
        let code = qr(&address);
        let screen = frame.area();
        let text_width = 72;
        let code_width = code.first().map_or(0, |line| line.width()) as u16;
        let code_height = code.len() as u16;
        let with_code =
            screen.width >= text_width + code_width + 8 && screen.height >= code_height + 2;
        let (width, height) = if with_code {
            (text_width + code_width + 8, code_height + 2)
        } else {
            (text_width + 4, rows.len() as u16 + 4)
        };
        let inner = popup(frame, title, width, height);
        let [text, _, image] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(if with_code { 2 } else { 0 }),
            Constraint::Length(if with_code { code_width } else { 0 }),
        ])
        .areas(inner);
        frame.render_widget(Paragraph::new(rows).wrap(Wrap { trim: true }), text);
        if with_code {
            lines(frame, image, code);
        }
    }
}

/// Two modules in each cell, one above the other. Always dark on white, or phones cannot read it.
fn qr(text: &str) -> Vec<Line<'static>> {
    const MARGIN: usize = 2;
    let Ok(code) = QrCode::with_error_correction_level(text, EcLevel::L) else {
        return Vec::new();
    };
    let size = code.width();
    let is_dark = |x: usize, y: usize| {
        let (Some(x), Some(y)) = (x.checked_sub(MARGIN), y.checked_sub(MARGIN)) else {
            return false;
        };
        x < size && y < size && code[(x, y)] == qrcode::Color::Dark
    };
    let style = Style::new()
        .fg(ratatui::style::Color::Rgb(0, 0, 0))
        .bg(ratatui::style::Color::Rgb(255, 255, 255));
    let full = size + 2 * MARGIN;
    (0..full)
        .step_by(2)
        .map(|y| {
            let row: String = (0..full)
                .map(|x| match (is_dark(x, y), is_dark(x, y + 1)) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                })
                .collect();
            Line::styled(row, style)
        })
        .collect()
}

fn clock_height(state: &State, scale: u16) -> u16 {
    let weather = if state.weather.is_some() { 4 } else { 1 };
    // Borders, digits, a gap, the date and another gap.
    2 + 5 * scale + 1 + 1 + 1 + weather
}

fn note_height(state: &State, width: u16) -> u16 {
    if state.saved.note.is_empty() {
        return 0;
    }
    let width = usize::from(width.saturating_sub(4)).max(1);
    let rows: usize = state
        .saved
        .note
        .lines()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum();
    rows.min(10) as u16 + 2
}

/// As a whole number, because `{:.0}` writes -0.3 as "-0".
fn degrees(celsius: f32) -> String {
    format!("{}°", celsius.round() as i32)
}

fn duration(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn draw_input(frame: &mut Frame, title: &str, hint: &str, input: &Input) {
    let inner = popup(frame, title, 74, 4);
    let column = input.cursor_column() as u16;
    let scroll = (column + 1).saturating_sub(inner.width);
    let rows = vec![Line::raw(input.text())];
    let [text, below] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(rows).scroll((0, scroll)), text);
    frame.render_widget(Span::styled(hint, DIM), below);
    frame.set_cursor_position((text.x + column - scroll, text.y));
}

fn draw_help(frame: &mut Frame, lang: Lang) {
    let own = lang.pick(
        [
            ("", ""),
            ("f", "focus on the selected task, pause and go on"),
            ("F  S", "skip to the next phase, stop"),
            ("n", "note"),
            ("c", "city for the weather"),
            ("", ""),
            ("1  2", "your day, the system"),
            ("r", "connect your PC or your phone"),
            ("z", "keep the screen on, or not"),
            ("q", "quit"),
        ],
        [
            ("", ""),
            ("f", "foco en la tarea elegida, pausar y seguir"),
            ("F  S", "saltar a la fase siguiente, parar"),
            ("n", "nota"),
            ("c", "ciudad para el tiempo"),
            ("", ""),
            ("1  2", "tu día, el sistema"),
            ("r", "conectar tu PC o tu móvil"),
            ("z", "pantalla siempre encendida, o no"),
            ("q", "salir"),
        ],
    );
    let keys: Vec<_> = tasks::keys(lang).into_iter().chain(own).collect();
    super::draw_keys(frame, &keys, lang);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Place;
    use crate::quick;
    use crate::system::{Disk, Gpu, Power, Process, Snapshot, Usage};
    use crate::weather::Weather;
    use chrono::TimeZone;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn today() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 27, 14, 32, 0).unwrap()
    }

    fn snapshot(name: &str, cpu: f32) -> Snapshot {
        const GB: u64 = 1024 * 1024 * 1024;
        let process = |name: &str, cpu, memory| Process {
            name: name.to_owned(),
            count: 2,
            cpu,
            memory,
        };
        let usage = |used, total| Usage {
            used: used * GB,
            total: total * GB,
        };
        Snapshot {
            name: name.to_owned(),
            os: "Linux 7.3 Arch Linux".to_owned(),
            uptime: 300_000,
            processor: "AMD Ryzen 7 7700X 8-Core Processor".to_owned(),
            cpu,
            cores: (0..16).map(|core| (core * 13 % 100) as f32).collect(),
            frequency: 4850,
            temperature: Some(62.0),
            memory: usage(16, 32),
            swap: usage(1, 8),
            gpus: vec![Gpu {
                name: "GeForce RTX 4070".to_owned(),
                percent: 71.0,
                memory: usage(5, 12),
                temperature: Some(64.0),
                power: Some(148.0),
            }],
            disks: vec![Disk {
                mount: "/".to_owned(),
                space: usage(590, 1000),
            }],
            read: 5_000_000,
            written: 900_000,
            down: 1_250_000,
            up: 82_000,
            processes: vec![
                process("rustc", 21.0, 2 * GB),
                process("firefox", 6.0, 3 * GB),
                process("code", 3.0, GB),
            ],
        }
    }

    /// The folder has to outlive the panel, because the database is in it.
    fn panel(is_full: bool) -> (Panel, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("qtask.db");
        let mut store = Store::open(&db).unwrap();
        let mut state = State::new(Config::default(), Saved::default());
        state.lang = Lang::En;
        if is_full {
            let now = today().naive_local();
            let tasks: Vec<_> = [
                "Renew the TLS certificate 2026-12-24 ! #ops @api",
                "Review PR #42 today at 16:00 @web",
                "Send the invoice today",
                "Water the plants every monday @home",
                "Learn about SQLite",
            ]
            .iter()
            .filter_map(|line| quick::parse(line, now).into_task(None))
            .collect();
            store.add(&tasks).unwrap();
            state.config.weather = Some(Place {
                name: "Madrid".to_owned(),
                latitude: 40.4,
                longitude: -3.7,
            });
            state.weather = Some(Weather::sample());
            state.saved.note = "Standup moved to 10:15\nAsk for access to staging".to_owned();
            state.focus.done = 3;
            state
                .focus
                .start_task("Review PR #42".to_owned(), Instant::now());
            state.power = Power {
                battery: Some(94),
                plugged: true,
            };
            state.latency = Some(Some(Duration::from_millis(14)));
            state.receive(snapshot("laptop", 12.0), true);
            for index in 0..200 {
                state.receive(snapshot("tower", 20.0 + (index * 7 % 60) as f32), false);
            }
        }
        let filter = Filter {
            done: Some(false),
            ..Filter::default()
        };
        let tasks = TaskList::new(store, filter, Lang::En, today().naive_local()).unwrap();
        (Panel::new(Shared::new(state, db), tasks, Lang::En), temp)
    }

    fn render(panel: &Panel, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| panel.draw(frame, today(), Instant::now()))
            .unwrap();
        terminal.backend().to_string()
    }

    fn expect(screen: &str, texts: &[&str]) {
        println!("{screen}");
        for text in texts {
            assert!(screen.contains(text), "{text:?} is missing");
        }
    }

    #[test]
    fn shows_the_whole_day() {
        let (panel, _temp) = panel(true);
        expect(
            &render(&panel, 190, 48),
            &[
                "Sunday, 27 December",
                "Rain likely around 18:00 (70 %)",
                "24 Dec    ! Renew the TLS certificate  #ops",
                "16:00       Review PR #42",
                "Ask for access to staging",
                "3 rounds today, 1 h 15 min",
                "tower",
                "rustc (2)",
                "GPU",
                "Battery 94 %, plugged in",
                "Internet 14 ms",
            ],
        );
    }

    #[test]
    fn shows_the_whole_system() {
        let (mut panel, _temp) = panel(true);
        panel.on_key(KeyCode::Char('2').into());
        expect(
            &render(&panel, 170, 48),
            &[
                "Everything is fine",
                "on for 3 days",
                "AMD Ryzen 7 7700X",
                "GeForce RTX 4070",
                "148 W",
                "swap 1.0 GB",
                "Processes by CPU",
                "410 GB free",
                "None so far",
            ],
        );
        panel.on_key(KeyCode::Char('m').into());
        panel.on_key(KeyCode::Right.into());
        let screen = render(&panel, 170, 48);
        assert!(screen.contains("Processes by memory"));
        assert!(screen.contains("12 %"), "{screen}");
    }

    #[test]
    fn a_small_window_keeps_the_clock_and_the_tasks() {
        let (panel, _temp) = panel(true);
        expect(
            &render(&panel, 80, 24),
            &["Sunday, 27 December", "Renew the TLS certificate"],
        );
    }

    #[test]
    fn focusing_takes_the_selected_task() {
        let (mut panel, _temp) = panel(true);
        panel.on_key(KeyCode::Char('S').into());
        panel.on_key(KeyCode::Down.into());
        panel.on_key(KeyCode::Char('f').into());
        let task = panel.shared.lock().focus.task.clone();
        assert_eq!(task.as_deref(), Some("Review PR #42"));
        panel.on_key(KeyCode::Char('f').into());
        assert!(panel.shared.lock().focus.is_paused());
    }

    #[test]
    fn typing_a_task_takes_every_key() {
        let (mut panel, _temp) = panel(false);
        for key in "aquit 2 f\n".chars() {
            let code = if key == '\n' {
                KeyCode::Enter
            } else {
                KeyCode::Char(key)
            };
            assert!(!panel.on_key(code.into()));
        }
        assert_eq!(panel.tasks.selected().unwrap().title, "quit 2 f");
        assert!(panel.on_key(KeyCode::Char('q').into()));
    }

    #[test]
    fn the_connection_has_a_code_for_the_phone() {
        let (mut panel, _temp) = panel(true);
        panel.shared.lock().config.web.key = "abcdefgh".to_owned();
        let server = Server::start(Reach::ThisMachine, 0, &panel.shared).unwrap();
        panel.server = Some(server);
        panel.mode = Mode::Connect;
        let screen = render(&panel, 170, 48);
        expect(&screen, &["#abcdefgh", "qtask connect", "▀"]);
    }

    #[test]
    fn no_size_breaks_it() {
        let sizes = [
            (1, 1),
            (5, 3),
            (20, 8),
            (40, 60),
            (100, 27),
            (130, 35),
            (300, 90),
        ];
        let mut input = Input::new("a text that is longer than the window ".repeat(5));
        input.insert("ñ");
        for is_full in [true, false] {
            let (mut panel, _temp) = panel(is_full);
            for page in [Page::Day, Page::System] {
                panel.page = page;
                for mode in [
                    Mode::Normal,
                    Mode::Help,
                    Mode::Connect,
                    Mode::Note(input.clone()),
                    Mode::City(input.clone()),
                ] {
                    panel.mode = mode;
                    for (width, height) in sizes {
                        render(&panel, width, height);
                    }
                }
            }
        }
    }

    #[test]
    fn there_is_no_minus_zero() {
        assert_eq!(degrees(-0.3), "0°");
        assert_eq!(degrees(-1.6), "-2°");
    }
}
