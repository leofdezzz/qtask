//! Graphics cards: NVIDIA through `nvidia-smi`, AMD through the files of the Linux driver.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use super::{Gpu, Usage};

const MIB: u64 = 1024 * 1024;

pub struct Gpus {
    nvidia: Option<Nvidia>,
    amd: Vec<PathBuf>,
}

impl Gpus {
    pub fn new() -> Self {
        Self {
            nvidia: Nvidia::start("nvidia-smi"),
            amd: amd_cards(Path::new("/sys/class/drm")),
        }
    }

    pub fn read(&self) -> Vec<Gpu> {
        let nvidia = self.nvidia.as_ref().map(Nvidia::read).unwrap_or_default();
        nvidia
            .into_iter()
            .chain(self.amd.iter().filter_map(|card| read_amd(card)))
            .collect()
    }
}

/// `nvidia-smi` takes a while to start, so a single one is left running.
struct Nvidia {
    child: Child,
    gpus: Arc<Mutex<Vec<Gpu>>>,
}

impl Nvidia {
    fn start(program: &str) -> Option<Self> {
        let mut command = Command::new(program);
        command
            .args([
                "--query-gpu=index,name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw",
                "--format=csv,noheader,nounits",
                "--loop=2",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().ok()?;
        let output = BufReader::new(child.stdout.take()?);
        let gpus = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&gpus);
        thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some((index, gpu)) = parse_nvidia(&line) {
                    let mut gpus = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    if gpus.len() <= index {
                        gpus.resize_with(index + 1, Gpu::default);
                    }
                    gpus[index] = gpu;
                }
            }
            shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        });
        Some(Self { child, gpus })
    }

    fn read(&self) -> Vec<Gpu> {
        self.gpus
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `0, NVIDIA GeForce RTX 4070, 35, 2048, 12282, 54, 61.20`; what a card lacks is `[N/A]`.
fn parse_nvidia(line: &str) -> Option<(usize, Gpu)> {
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    let [index, name, percent, used, total, temperature, power] = fields[..] else {
        return None;
    };
    let index = index.parse().ok().filter(|index| *index < 16)?;
    let mebibytes = |text: &str| text.parse::<u64>().unwrap_or(0) * MIB;
    let gpu = Gpu {
        name: name.trim_start_matches("NVIDIA ").to_owned(),
        percent: percent.parse().unwrap_or(0.0),
        memory: Usage {
            used: mebibytes(used),
            total: mebibytes(total),
        },
        temperature: temperature.parse().ok(),
        power: power.parse().ok(),
    };
    Some((index, gpu))
}

fn amd_cards(drm: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(drm).into_iter().flatten().flatten();
    let mut cards: Vec<_> = entries
        // `card1`, but not its connectors, such as `card1-HDMI-A-1`.
        .filter(|entry| !entry.file_name().to_string_lossy().contains('-'))
        .map(|entry| entry.path().join("device"))
        .filter(|device| device.join("gpu_busy_percent").exists())
        .collect();
    cards.sort();
    // `renderD128` leads to the same device as `card1`.
    let mut seen = Vec::new();
    cards.retain(|device| {
        let real = device.canonicalize().unwrap_or_else(|_| device.clone());
        let is_new = !seen.contains(&real);
        seen.push(real);
        is_new
    });
    cards
}

fn read_amd(device: &Path) -> Option<Gpu> {
    let number =
        |path: &Path| -> Option<u64> { fs::read_to_string(path).ok()?.trim().parse().ok() };
    let sensors = fs::read_dir(device.join("hwmon"))
        .ok()
        .and_then(|mut entries| entries.next())
        .and_then(Result::ok)
        .map(|entry| entry.path());
    let sensor = |file: &str| number(&sensors.as_ref()?.join(file));
    Some(Gpu {
        name: "AMD Radeon".to_owned(),
        percent: number(&device.join("gpu_busy_percent"))? as f32,
        memory: Usage {
            used: number(&device.join("mem_info_vram_used")).unwrap_or(0),
            total: number(&device.join("mem_info_vram_total")).unwrap_or(0),
        },
        // Thousandths of a degree and millionths of a watt.
        temperature: sensor("temp1_input").map(|value| value as f32 / 1e3),
        power: sensor("power1_average").map(|value| value as f32 / 1e6),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_line_of_nvidia_smi() {
        let line = "0, NVIDIA GeForce RTX 4070, 35, 2048, 12282, 54, 61.20";
        let (index, gpu) = parse_nvidia(line).unwrap();
        assert_eq!((index, gpu.name.as_str()), (0, "GeForce RTX 4070"));
        assert_eq!((gpu.percent, gpu.temperature), (35.0, Some(54.0)));
        assert_eq!(gpu.memory.used, 2048 * MIB);

        let (_, old) = parse_nvidia("1, Quadro, 5, 10, 100, 40, [N/A]").unwrap();
        assert_eq!(old.power, None);
        assert_eq!(parse_nvidia("No devices were found"), None);
    }

    #[test]
    fn reads_the_files_of_an_amd_card() {
        let temp = tempfile::tempdir().unwrap();
        let device = temp.path().join("card1/device");
        fs::create_dir_all(device.join("hwmon/hwmon3")).unwrap();
        fs::create_dir_all(temp.path().join("card1-HDMI-A-1/device")).unwrap();
        fs::create_dir_all(temp.path().join("card0/device")).unwrap();
        for (file, value) in [
            ("gpu_busy_percent", "42\n"),
            ("mem_info_vram_used", "1000\n"),
            ("mem_info_vram_total", "4000\n"),
            ("hwmon/hwmon3/temp1_input", "61000\n"),
            ("hwmon/hwmon3/power1_average", "95000000\n"),
        ] {
            fs::write(device.join(file), value).unwrap();
        }

        let cards = amd_cards(temp.path());
        assert_eq!(cards, std::slice::from_ref(&device));
        let gpu = read_amd(&device).unwrap();
        assert_eq!((gpu.percent, gpu.memory.percent()), (42.0, 25.0));
        assert_eq!((gpu.temperature, gpu.power), (Some(61.0), Some(95.0)));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_nvidia_smi_running_and_stops_it() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join("nvidia-smi");
        let script = "#!/bin/sh\necho '0, NVIDIA Fake, 35, 1, 2, 54, 61'\necho '1, NVIDIA Other, 7, 1, 2, 40, 20'\nexec sleep 60\n";
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

        let nvidia = Nvidia::start(program.to_str().unwrap()).unwrap();
        let start = std::time::Instant::now();
        while nvidia.read().len() < 2 && start.elapsed().as_secs() < 10 {
            thread::sleep(std::time::Duration::from_millis(10));
        }
        let names: Vec<_> = nvidia.read().into_iter().map(|gpu| gpu.name).collect();
        assert_eq!(names, ["Fake", "Other"]);
        drop(nvidia); // Must not wait for the minute to pass.
        assert!(start.elapsed().as_secs() < 20);
        assert!(Nvidia::start("/missing/nvidia-smi").is_none());
    }
}
