//! The last hour of every machine, and the problems that show in it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use super::{PERIOD, Snapshot, bytes};
use crate::lang::Lang;

/// One hour.
const MAX_POINTS: usize = 3600 / PERIOD.as_secs() as usize;
const MAX_EPISODES: usize = 20;
/// Without news for this long, a machine counts as disconnected.
const SILENCE: Duration = Duration::from_secs(12);
/// A problem that has started lasts until the value falls this much below the limit.
const MARGIN: f32 = 5.0;

/// The figures that are drawn over time, as a list to keep the JSON short.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point(
    /// Unix time.
    pub i64,
    /// CPU, memory and GPU, in percent.
    pub f32,
    pub f32,
    pub Option<f32>,
    /// Degrees.
    pub Option<f32>,
    /// Network down and up, disk read and written, in bytes per second.
    pub u64,
    pub u64,
    pub u64,
    pub u64,
);

impl Point {
    pub fn new(snapshot: &Snapshot, at: i64) -> Self {
        let round = |value: f32| (value * 10.0).round() / 10.0;
        let gpus = snapshot.gpus.iter().map(|gpu| gpu.percent);
        Self(
            at,
            round(snapshot.cpu),
            round(snapshot.memory.percent()),
            gpus.reduce(f32::max).map(round),
            snapshot.temperature.map(round),
            snapshot.down,
            snapshot.up,
            snapshot.read,
            snapshot.written,
        )
    }
}

/// From where on something is a problem: percentages, and degrees for the temperature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub cpu: f32,
    pub memory: f32,
    pub temperature: f32,
    pub disk: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cpu: 90.0,
            memory: 90.0,
            temperature: 90.0,
            disk: 92.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Cpu,
    Memory,
    Temperature,
    Gpu,
    Disk(String),
}

/// A problem from its start to its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub kind: Kind,
    /// The worst value.
    pub peak: f32,
    /// The process behind it, when it can be told.
    pub culprit: Option<String>,
    pub started: DateTime<Local>,
    pub ended: Option<DateTime<Local>>,
}

impl Episode {
    /// `Memory almost full`
    pub fn title(&self, lang: Lang) -> String {
        match &self.kind {
            Kind::Cpu => lang
                .pick("Processor at its limit", "Procesador al límite")
                .into(),
            Kind::Memory => lang.pick("Memory almost full", "Memoria casi llena").into(),
            Kind::Temperature => lang
                .pick("Processor too hot", "Procesador muy caliente")
                .into(),
            Kind::Gpu => lang
                .pick("Graphics card too hot", "Gráfica muy caliente")
                .into(),
            Kind::Disk(mount) => lang.pick(
                format!("Disk {mount} almost full"),
                format!("Disco {mount} casi lleno"),
            ),
        }
    }

    /// `97 %, mostly firefox`
    pub fn detail(&self, lang: Lang) -> String {
        let unit = match self.kind {
            Kind::Temperature | Kind::Gpu => "°C",
            _ => "%",
        };
        match &self.culprit {
            Some(name) => {
                let mostly = lang.pick("mostly", "sobre todo por");
                format!("{:.0} {unit}, {mostly} {name}", self.peak)
            }
            None => format!("{:.0} {unit}", self.peak),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Machine {
    pub snapshot: Snapshot,
    /// The machine that runs the panel, as opposed to the ones that connect to it.
    pub is_local: bool,
    pub history: VecDeque<Point>,
    pub seen: Instant,
    pub seen_at: DateTime<Local>,
    /// The latest first.
    pub episodes: VecDeque<Episode>,
}

impl Machine {
    pub fn is_silent(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.seen) > SILENCE
    }

    pub fn problems(&self) -> impl Iterator<Item = &Episode> {
        self.episodes
            .iter()
            .filter(|episode| episode.ended.is_none())
    }

    /// One sentence about the state of the machine.
    pub fn summary(&self, now: Instant, lang: Lang) -> String {
        if self.is_silent(now) {
            let time = self.seen_at.format("%H:%M");
            return lang.pick(
                format!("No news since {time}"),
                format!("Sin noticias desde las {time}"),
            );
        }
        match self.problems().next() {
            Some(problem) => format!("{}: {}", problem.title(lang), problem.detail(lang)),
            None => lang.pick("Everything is fine", "Todo va bien").to_owned(),
        }
    }

    /// Opens and closes problems. Returns the new ones.
    fn check(&mut self, limits: &Limits, at: DateTime<Local>) -> Vec<Episode> {
        let snapshot = &self.snapshot;
        let mut kinds = vec![
            (Kind::Cpu, limits.cpu, self.lowest(60, |point| point.1)),
            (
                Kind::Memory,
                limits.memory,
                self.lowest(20, |point| point.2),
            ),
        ];
        if snapshot.temperature.is_some() {
            let lowest = self.lowest(20, |point| point.4.unwrap_or(0.0));
            kinds.push((Kind::Temperature, limits.temperature, lowest));
        }
        let hottest = snapshot.gpus.iter().filter_map(|gpu| gpu.temperature);
        if let Some(celsius) = hottest.reduce(f32::max) {
            kinds.push((Kind::Gpu, limits.temperature, Some(celsius)));
        }
        for disk in &snapshot.disks {
            let kind = Kind::Disk(disk.mount.clone());
            kinds.push((kind, limits.disk, Some(disk.space.percent())));
        }

        let mut started = Vec::new();
        for (kind, limit, value) in kinds {
            let open = self
                .episodes
                .iter_mut()
                .find(|episode| episode.kind == kind && episode.ended.is_none());
            let value = value.unwrap_or(0.0);
            match open {
                Some(episode) if value < limit - MARGIN => episode.ended = Some(at),
                Some(episode) => episode.peak = episode.peak.max(value),
                None if value >= limit => started.push(Episode {
                    culprit: culprit(&kind, snapshot),
                    kind,
                    peak: value,
                    started: at,
                    ended: None,
                }),
                None => {}
            }
        }
        for episode in &started {
            self.episodes.push_front(episode.clone());
        }
        self.episodes.truncate(MAX_EPISODES);
        started
    }

    /// The lowest value of the last seconds: if it is high, it has been high all along.
    /// `None` while there are not enough measurements.
    fn lowest(&self, seconds: u64, value: impl Fn(&Point) -> f32) -> Option<f32> {
        let count = (seconds / PERIOD.as_secs()) as usize;
        if self.history.len() < count {
            return None;
        }
        let recent = self.history.iter().rev().take(count);
        recent.map(value).reduce(f32::min)
    }
}

/// The process to blame, if one stands out.
fn culprit(kind: &Kind, snapshot: &Snapshot) -> Option<String> {
    match kind {
        Kind::Cpu | Kind::Temperature => {
            let top = *snapshot.top_by_cpu().first()?;
            (top.cpu >= 15.0).then(|| top.name.clone())
        }
        Kind::Memory => {
            let top = *snapshot.top_by_memory().first()?;
            (top.memory >= snapshot.memory.total / 10).then(|| top.name.clone())
        }
        Kind::Gpu | Kind::Disk(_) => None,
    }
}

#[derive(Debug, Default)]
pub struct Machines {
    list: Vec<Machine>,
    limits: Limits,
}

impl Machines {
    pub fn new(limits: Limits) -> Self {
        Self {
            list: Vec::new(),
            limits,
        }
    }

    /// The local one goes last: the others are the reason to look at the panel.
    pub fn iter(&self) -> impl Iterator<Item = &Machine> {
        self.list.iter()
    }

    pub fn get(&self, name: &str, is_local: bool) -> Option<&Machine> {
        self.list
            .iter()
            .find(|machine| machine.snapshot.name == name && machine.is_local == is_local)
    }

    /// Saves a measurement and returns the problems that start with it.
    pub fn receive(
        &mut self,
        snapshot: Snapshot,
        is_local: bool,
        now: Instant,
        at: DateTime<Local>,
    ) -> Vec<Episode> {
        let known = self.list.iter_mut().position(|machine| {
            machine.snapshot.name == snapshot.name && machine.is_local == is_local
        });
        let index = known.unwrap_or_else(|| {
            let index = self.list.iter().position(|machine| machine.is_local);
            let index = index.unwrap_or(self.list.len());
            let machine = Machine {
                snapshot: Snapshot::default(),
                is_local,
                history: VecDeque::new(),
                seen: now,
                seen_at: at,
                episodes: VecDeque::new(),
            };
            self.list.insert(index, machine);
            index
        });
        let machine = &mut self.list[index];
        if machine.is_silent(now) {
            // The minutes before the pause say nothing about the present.
            for episode in &mut machine.episodes {
                episode.ended.get_or_insert(machine.seen_at);
            }
        }
        machine
            .history
            .push_back(Point::new(&snapshot, at.timestamp()));
        if machine.history.len() > MAX_POINTS {
            machine.history.pop_front();
        }
        machine.snapshot = snapshot;
        machine.seen = now;
        machine.seen_at = at;
        machine.check(&self.limits, at)
    }
}

/// `3 days`, `2 h 15 min`
pub fn uptime(seconds: u64, lang: Lang) -> String {
    let minutes = seconds / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, hours) => format!("{hours} h {minutes} min"),
        (1, hours) => format!("1 {} {hours} h", lang.pick("day", "día")),
        (days, _) => format!("{days} {}", lang.pick("days", "días")),
    }
}

/// `12 GB of 32 GB`
pub fn usage(usage: super::Usage, lang: Lang) -> String {
    let of = lang.pick("of", "de");
    format!(
        "{} {of} {}",
        bytes(usage.used, lang),
        bytes(usage.total, lang)
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Disk, Process, Usage};
    use super::*;

    fn snapshot(cpu: f32, memory: u64) -> Snapshot {
        Snapshot {
            name: "tower".into(),
            cpu,
            memory: Usage {
                used: memory,
                total: 100,
            },
            processes: vec![Process {
                name: "rustc".into(),
                cpu,
                memory,
                count: 1,
            }],
            ..Snapshot::default()
        }
    }

    /// Sends the same measurement for some seconds.
    fn feed(
        machines: &mut Machines,
        clock: &mut u64,
        seconds: u64,
        snapshot: &Snapshot,
    ) -> Vec<Kind> {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let start = *START.get_or_init(Instant::now);
        let mut kinds = Vec::new();
        for _ in 0..seconds / 2 {
            *clock += 2;
            let now = start + Duration::from_secs(*clock);
            let at = DateTime::from_timestamp(*clock as i64, 0).unwrap().into();
            let started = machines.receive(snapshot.clone(), false, now, at);
            kinds.extend(started.into_iter().map(|episode| episode.kind));
        }
        kinds
    }

    #[test]
    fn a_short_peak_is_not_a_problem_but_a_long_one_is_told_once() {
        let mut machines = Machines::default();
        let mut clock = 0;
        assert!(feed(&mut machines, &mut clock, 70, &snapshot(10.0, 50)).is_empty());
        assert!(feed(&mut machines, &mut clock, 40, &snapshot(98.0, 50)).is_empty());
        assert_eq!(
            feed(&mut machines, &mut clock, 60, &snapshot(98.0, 50)),
            [Kind::Cpu]
        );

        let machine = machines.get("tower", false).unwrap();
        assert_eq!(
            machine.summary(machine.seen, Lang::En),
            "Processor at its limit: 98 %, mostly rustc"
        );
        // Hovering around the limit is the same problem.
        assert!(feed(&mut machines, &mut clock, 80, &snapshot(87.0, 50)).is_empty());
        assert_eq!(machines.get("tower", false).unwrap().problems().count(), 1);

        feed(&mut machines, &mut clock, 10, &snapshot(10.0, 50));
        let machine = machines.get("tower", false).unwrap();
        assert_eq!(machine.problems().count(), 0);
        assert_eq!(machine.episodes.len(), 1);
        assert_eq!(machine.summary(machine.seen, Lang::Es), "Todo va bien");
    }

    #[test]
    fn memory_and_disks_have_their_own_limits() {
        let mut machines = Machines::default();
        let full = Disk {
            mount: "/home".into(),
            space: Usage {
                used: 97,
                total: 100,
            },
        };
        let snapshot = Snapshot {
            disks: vec![full],
            ..snapshot(5.0, 95)
        };
        let kinds = feed(&mut machines, &mut 0, 30, &snapshot);
        assert_eq!(kinds, [Kind::Disk("/home".into()), Kind::Memory]);
    }

    #[test]
    fn silence_closes_the_problems_and_history_is_limited() {
        let mut machines = Machines::default();
        let mut clock = 0;
        feed(&mut machines, &mut clock, 4000, &snapshot(5.0, 95));
        let machine = machines.get("tower", false).unwrap();
        assert_eq!(machine.history.len(), MAX_POINTS);
        assert_eq!(machine.problems().count(), 1);
        let later = machine.seen + Duration::from_secs(20);
        assert!(
            machine
                .summary(later, Lang::En)
                .starts_with("No news since")
        );

        clock += 60;
        feed(&mut machines, &mut clock, 2, &snapshot(5.0, 10));
        assert_eq!(machines.get("tower", false).unwrap().problems().count(), 0);
    }

    #[test]
    fn the_local_machine_goes_last() {
        let mut machines = Machines::default();
        let now = Instant::now();
        for (name, is_local) in [("laptop", true), ("tower", false), ("server", false)] {
            let snapshot = Snapshot {
                name: name.into(),
                ..Snapshot::default()
            };
            machines.receive(snapshot, is_local, now, Local::now());
        }
        let names: Vec<_> = machines.iter().map(|m| m.snapshot.name.as_str()).collect();
        assert_eq!(names, ["tower", "server", "laptop"]);
    }

    #[test]
    fn uptime_keeps_what_matters() {
        assert_eq!(uptime(90, Lang::En), "1 min");
        assert_eq!(uptime(8100, Lang::En), "2 h 15 min");
        assert_eq!(uptime(100_000, Lang::Es), "1 día 3 h");
        assert_eq!(uptime(300_000, Lang::Es), "3 días");
    }
}
