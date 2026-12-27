//! Runs `qtask connect` in the background from the moment the user logs in, with what each system
//! offers for that. The address is in the configuration, not here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};

/// Returns the file that makes it start.
pub fn install() -> Result<String> {
    let program = std::env::current_exe().context("cannot tell where qtask is installed")?;
    let path = path()?;
    fs::create_dir_all(path.parent().context("no folder for it")?)?;
    stop(&path);
    fs::write(&path, content(&program))
        .with_context(|| format!("cannot write {}", path.display()))?;
    start(&path)?;
    Ok(path.display().to_string())
}

/// Returns whether it was installed.
pub fn uninstall() -> Result<bool> {
    let path = path()?;
    if !path.exists() {
        return Ok(false);
    }
    stop(&path);
    fs::remove_file(&path).with_context(|| format!("cannot delete {}", path.display()))?;
    Ok(true)
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    ensure!(status.success(), "{program} {} failed", args.join(" "));
    Ok(())
}

/// The same, when there may be nothing to do.
fn try_run(program: &str, args: &[&str]) {
    let _ = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    const UNIT: &str = "qtask-connect.service";

    pub fn path() -> Result<PathBuf> {
        let config = dirs::config_dir().context("no user configuration folder found")?;
        Ok(config.join("systemd/user").join(UNIT))
    }

    pub fn content(program: &Path) -> String {
        // Inside quotes, systemd still gives a meaning to these.
        let program = program
            .display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
            .replace('$', "$$");
        format!(
            "[Unit]\n\
             Description=Send the state of this machine to qtask panel\n\
             \n\
             [Service]\n\
             ExecStart=\"{program}\" connect\n\
             Restart=on-failure\n\
             RestartSec=30\n\
             \n\
             [Install]\n\
             WantedBy=default.target\n"
        )
    }

    pub fn start(_path: &Path) -> Result<()> {
        run("systemctl", &["--user", "daemon-reload"])?;
        run("systemctl", &["--user", "enable", "--quiet", UNIT])?;
        run("systemctl", &["--user", "restart", UNIT])
    }

    pub fn stop(path: &Path) {
        if path.exists() {
            try_run("systemctl", &["--user", "disable", "--now", UNIT]);
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    const LABEL: &str = "io.github.leofdezzz.qtask.connect";

    pub fn path() -> Result<PathBuf> {
        let home = dirs::home_dir().context("no home folder found")?;
        Ok(home.join(format!("Library/LaunchAgents/{LABEL}.plist")))
    }

    pub fn content(program: &Path) -> String {
        let program = program
            .display()
            .to_string()
            .replace('&', "&amp;")
            .replace('<', "&lt;");
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{program}</string>
        <string>connect</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
        )
    }

    pub fn start(path: &Path) -> Result<()> {
        run("launchctl", &["load", "-w", &path.to_string_lossy()])
    }

    pub fn stop(path: &Path) {
        if path.exists() {
            try_run("launchctl", &["unload", "-w", &path.to_string_lossy()]);
        }
    }
}

#[cfg(windows)]
mod system {
    use super::*;

    /// Scripts of the Startup folder run at login; this one opens no window.
    pub fn path() -> Result<PathBuf> {
        let roaming = dirs::config_dir().context("no user configuration folder found")?;
        Ok(roaming
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup")
            .join("qtask-connect.vbs"))
    }

    pub fn content(program: &Path) -> String {
        let program = program.display();
        format!("CreateObject(\"WScript.Shell\").Run \"\"\"{program}\"\" connect\", 0, False\r\n")
    }

    pub fn start(path: &Path) -> Result<()> {
        run("wscript.exe", &["//B", &path.to_string_lossy()])
    }

    pub fn stop(_path: &Path) {
        // Every other qtask that is connected, but not this one.
        let filter = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='qtask.exe'\" | \
             Where-Object {{ $_.CommandLine -like '* connect' -and $_.ProcessId -ne {} }} | \
             ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}",
            std::process::id()
        );
        try_run("powershell.exe", &["-NoProfile", "-Command", &filter]);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod system {
    use super::*;

    pub fn path() -> Result<PathBuf> {
        anyhow::bail!("not available on this system; leave `qtask connect` open instead")
    }

    pub fn content(_program: &Path) -> String {
        String::new()
    }

    pub fn start(_path: &Path) -> Result<()> {
        Ok(())
    }

    pub fn stop(_path: &Path) {}
}

use system::{content, path, start, stop};
