//! How a machine is doing: what is measured, its recent history and what is wrong with it.

mod gpu;
mod history;
mod sampler;

use serde::{Deserialize, Serialize};

pub use history::{Episode, Limits, Machine, Machines, Point, uptime, usage};
pub use sampler::{Power, Sampler, latency, power};

/// How often machines are measured.
pub const PERIOD: std::time::Duration = std::time::Duration::from_secs(2);

/// One measurement of a whole machine. This is what `qtask connect` sends, so every field needs a
/// default: the two ends can be different versions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub name: String,
    pub os: String,
    /// Seconds since it started.
    pub uptime: u64,
    pub processor: String,
    /// Percentage of the whole processor.
    pub cpu: f32,
    pub cores: Vec<f32>,
    /// MHz.
    pub frequency: u64,
    pub temperature: Option<f32>,
    pub memory: Usage,
    pub swap: Usage,
    pub gpus: Vec<Gpu>,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub read: u64,
    pub written: u64,
    pub down: u64,
    pub up: u64,
    /// The ones that use the most processor or the most memory.
    pub processes: Vec<Process>,
}

/// Bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
}

impl Usage {
    pub fn percent(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.used as f64 / self.total as f64 * 100.0) as f32
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gpu {
    pub name: String,
    pub percent: f32,
    pub memory: Usage,
    pub temperature: Option<f32>,
    /// Watts.
    pub power: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Disk {
    pub mount: String,
    pub space: Usage,
}

/// All the processes with the same name, together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Process {
    pub name: String,
    pub count: u32,
    /// Percentage of the whole processor.
    pub cpu: f32,
    /// Bytes.
    pub memory: u64,
}

impl Snapshot {
    pub fn top_by_cpu(&self) -> Vec<&Process> {
        let mut top: Vec<_> = self.processes.iter().collect();
        top.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        top
    }

    pub fn top_by_memory(&self) -> Vec<&Process> {
        let mut top: Vec<_> = self.processes.iter().collect();
        top.sort_by_key(|process| std::cmp::Reverse(process.memory));
        top
    }
}

/// `3.4 GB`, with the decimal comma of Spanish.
pub fn bytes(amount: u64, lang: crate::lang::Lang) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut amount = amount as f64;
    let mut unit = 0;
    while amount >= 999.5 && unit < UNITS.len() - 1 {
        amount /= 1024.0;
        unit += 1;
    }
    let decimals = usize::from(unit >= 2 && amount < 9.95);
    let text = format!("{amount:.decimals$} {}", UNITS[unit]);
    lang.pick(text.clone(), text.replace('.', ","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    #[test]
    fn sizes_are_short() {
        assert_eq!(bytes(0, Lang::En), "0 B");
        assert_eq!(bytes(1023, Lang::En), "1 KB");
        let size = 3 * 1024 * 1024 * 1024 + 400 * 1024 * 1024;
        assert_eq!(bytes(size, Lang::En), "3.4 GB");
        assert_eq!(bytes(size, Lang::Es), "3,4 GB");
    }

    #[test]
    fn accepts_what_other_versions_send() {
        let snapshot: Snapshot =
            serde_json::from_str(r#"{"name":"pc","cpu":3.5,"new_field":[1]}"#).unwrap();
        assert_eq!((snapshot.name.as_str(), snapshot.cpu), ("pc", 3.5));
    }
}
