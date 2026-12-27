//! Measures the machine this runs on.

use std::collections::HashMap;
use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use sysinfo::{
    Components, CpuRefreshKind, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System,
};

use super::gpu::Gpus;
use super::{Disk, Process, Snapshot, Usage};

/// How many processes to keep of each order, by processor and by memory.
const TOP_PROCESSES: usize = 10;
/// Boot partitions and the like only add noise.
const SMALLEST_DISK: u64 = 2 * 1024 * 1024 * 1024;

pub struct Sampler {
    system: System,
    // Virtual machines and some systems lack one or another.
    networks: Option<Networks>,
    components: Option<Components>,
    disks: Option<Disks>,
    gpus: Gpus,
    name: String,
    os: String,
    last: Instant,
}

impl Sampler {
    pub fn new() -> Result<Self> {
        let mut system = System::new().context("cannot read the state of the system")?;
        system.refresh_cpu_usage();
        Ok(Self {
            system,
            networks: Networks::new_with_refreshed_list().ok(),
            components: Components::new_with_refreshed_list().ok(),
            disks: Disks::new_with_refreshed_list().ok(),
            gpus: Gpus::new(),
            name: System::host_name().unwrap_or_else(|_| "PC".to_owned()),
            os: System::long_os_version().unwrap_or_default(),
            last: Instant::now(),
        })
    }

    /// Rates cover the time since the previous call.
    pub fn sample(&mut self) -> Snapshot {
        self.refresh();
        let seconds = self.last.elapsed().as_secs_f64().max(0.1);
        self.last = Instant::now();
        let per_second = |amount: u64| (amount as f64 / seconds) as u64;

        // The busiest interface: bridges and tunnels repeat the traffic of the real one.
        let (down, up) = self
            .networks
            .iter()
            .flat_map(|networks| networks.iter())
            .filter(|(name, _)| !name.to_string_lossy().starts_with("lo"))
            .map(|(_, data)| (data.received(), data.transmitted()))
            .max_by_key(|(down, up)| down + up)
            .unwrap_or_default();
        let (disks, read, written) = self.disks();
        let cpus = self.system.cpus();
        Snapshot {
            name: self.name.clone(),
            os: self.os.clone(),
            uptime: System::uptime().unwrap_or(0),
            processor: cpus.first().map_or("", |cpu| cpu.brand()).trim().to_owned(),
            cpu: self.system.global_cpu_usage(),
            cores: cpus.iter().map(|cpu| cpu.usage().round()).collect(),
            frequency: cpus.iter().map(|cpu| cpu.frequency()).max().unwrap_or(0),
            temperature: self.temperature(),
            memory: Usage {
                used: self.system.used_memory(),
                total: self.system.total_memory(),
            },
            swap: Usage {
                used: self.system.used_swap(),
                total: self.system.total_swap(),
            },
            gpus: self.gpus.read(),
            disks,
            read: per_second(read),
            written: per_second(written),
            down: per_second(down),
            up: per_second(up),
            processes: self.processes(),
        }
    }

    fn refresh(&mut self) {
        let cpu = CpuRefreshKind::nothing().with_usage().with_frequency();
        self.system.refresh_cpu_specifics(cpu);
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks(),
        );
        if let Some(networks) = &mut self.networks {
            networks.refresh(true);
        }
        if let Some(components) = &mut self.components {
            components.refresh(false);
        }
        if let Some(disks) = &mut self.disks {
            disks.refresh(true);
        }
    }

    /// Every disk once, with the bytes read and written since the last time. Some systems show the
    /// same disk several times, one for each place where it is mounted.
    fn disks(&self) -> (Vec<Disk>, u64, u64) {
        let mut by_device: HashMap<_, (Disk, u64, u64)> = HashMap::new();
        for disk in self.disks.iter().flat_map(|disks| disks.iter()) {
            if disk.total_space() < SMALLEST_DISK {
                continue;
            }
            let mount = disk.mount_point().to_string_lossy().into_owned();
            // A Mac shows its system disk as two halves that share the space.
            if mount.starts_with("/System/Volumes") {
                continue;
            }
            let space = Usage {
                used: disk.total_space().saturating_sub(disk.available_space()),
                total: disk.total_space(),
            };
            let usage = disk.usage();
            let new = (Disk { mount, space }, usage.read_bytes, usage.written_bytes);
            by_device
                .entry(disk.name().to_owned())
                .and_modify(|(known, ..)| {
                    if new.0.mount.len() < known.mount.len() {
                        *known = new.0.clone();
                    }
                })
                .or_insert(new);
        }
        let read = by_device.values().map(|(_, read, _)| read).sum();
        let written = by_device.values().map(|(.., written)| written).sum();
        let mut disks: Vec<_> = by_device.into_values().map(|(disk, ..)| disk).collect();
        disks.sort_by(|a, b| a.mount.cmp(&b.mount));
        (disks, read, written)
    }

    fn temperature(&self) -> Option<f32> {
        const PROCESSOR: [&str; 5] = ["package", "tctl", "tdie", "cpu", "core"];
        PROCESSOR.iter().find_map(|name| {
            self.components
                .iter()
                .flat_map(|components| components.iter())
                .filter(|component| component.label().to_lowercase().contains(name))
                .filter_map(|component| component.temperature())
                .filter(|celsius| celsius.is_finite() && *celsius > 0.0)
                .max_by(f32::total_cmp)
        })
    }

    fn processes(&self) -> Vec<Process> {
        let cores = self.system.cpus().len().max(1) as f32;
        let mut by_name: HashMap<String, Process> = HashMap::new();
        for process in self.system.processes().values() {
            let name = process.name().to_string_lossy().into_owned();
            let total = by_name.entry(name.clone()).or_insert_with(|| Process {
                name,
                ..Process::default()
            });
            total.count += 1;
            total.cpu += process.cpu_usage() / cores;
            total.memory += process.memory();
        }
        let mut all: Vec<_> = by_name.into_values().collect();
        // First the ones by memory, then what is left by processor.
        all.sort_by_key(|process| std::cmp::Reverse(process.memory));
        let mut rest = all.split_off(TOP_PROCESSES.min(all.len()));
        rest.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        all.extend(rest.into_iter().take(TOP_PROCESSES));
        for process in &mut all {
            process.cpu = (process.cpu * 10.0).round() / 10.0;
        }
        all
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Power {
    /// Percentage; `None` without a battery.
    pub battery: Option<u8>,
    pub plugged: bool,
}

/// Battery and charger, from the files of Linux. Elsewhere it is as if it had no battery.
pub fn power() -> Power {
    let supplies = fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    let mut power = Power::default();
    for supply in supplies {
        let read = |file: &str| {
            fs::read_to_string(supply.join(file))
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        match read("type").as_str() {
            // Mice and headphones also show up as batteries, with this scope.
            "Battery" if read("scope") != "Device" => power.battery = read("capacity").parse().ok(),
            "Mains" | "USB" if read("online") == "1" => power.plugged = true,
            _ => {}
        }
    }
    power.plugged |= power.battery.is_none();
    power
}

/// Time to open a connection to a public DNS server; `None` without internet.
pub fn latency() -> Option<Duration> {
    ["1.1.1.1:443", "8.8.8.8:443"].iter().find_map(|address| {
        let address: SocketAddr = address.parse().ok()?;
        let start = Instant::now();
        TcpStream::connect_timeout(&address, Duration::from_secs(2)).ok()?;
        Some(start.elapsed())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_this_machine() {
        let mut sampler = Sampler::new().unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let snapshot = sampler.sample();
        assert!(!snapshot.name.is_empty());
        assert!(!snapshot.cores.is_empty());
        assert!(snapshot.memory.used > 0 && snapshot.memory.used <= snapshot.memory.total);
        assert!((0.0..=100.0).contains(&snapshot.cpu), "{}", snapshot.cpu);
        assert!(!snapshot.processes.is_empty());
        assert!(snapshot.processes.len() <= 2 * TOP_PROCESSES);
    }
}
