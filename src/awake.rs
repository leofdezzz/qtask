//! Keeps the screen on while the panel is in sight, as video players do.
//!
//! On Linux through `org.freedesktop.ScreenSaver`, on macOS with `caffeinate`. In both the request
//! ends with this process, so closing the panel in any way brings the screen lock back.

use anyhow::Result;

#[cfg(target_os = "linux")]
pub struct Awake(zbus::blocking::Connection);

#[cfg(target_os = "linux")]
impl Awake {
    pub fn start(reason: &str) -> Result<Self> {
        const SERVICE: &str = "org.freedesktop.ScreenSaver";
        let connection = zbus::blocking::Connection::session()?;
        connection.call_method(
            Some(SERVICE),
            "/org/freedesktop/ScreenSaver",
            Some(SERVICE),
            "Inhibit",
            &("qtask", reason),
        )?;
        Ok(Self(connection))
    }

    pub fn stop(self) {
        // Closing can only fail if the connection was already gone.
        let _ = self.0.close();
    }
}

#[cfg(target_os = "macos")]
pub struct Awake(std::process::Child);

#[cfg(target_os = "macos")]
impl Awake {
    pub fn start(_reason: &str) -> Result<Self> {
        let pid = std::process::id().to_string();
        let child = std::process::Command::new("caffeinate")
            .args(["-d", "-i", "-w", &pid])
            .spawn()?;
        Ok(Self(child))
    }

    pub fn stop(mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub struct Awake;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl Awake {
    pub fn start(_reason: &str) -> Result<Self> {
        anyhow::bail!("not available on this system")
    }

    pub fn stop(self) {}
}
