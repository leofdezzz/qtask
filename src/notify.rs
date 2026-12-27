//! Desktop notifications, with the tool that each system already has.

use std::process::{Command, Stdio};
use std::thread;

/// Returns at once. If the system has no way to notify, nothing happens.
pub fn send(title: &str, body: &str) {
    let mut command = command(title, body);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    thread::spawn(move || {
        let _ = command.status();
    });
}

#[cfg(target_os = "macos")]
fn command(title: &str, body: &str) -> Command {
    let mut command = Command::new("osascript");
    // As arguments, so that no text can be taken for a script.
    command.args([
        "-e",
        "on run argv",
        "-e",
        "display notification (item 2 of argv) with title (item 1 of argv)",
        "-e",
        "end run",
        "--",
        title,
        body,
    ]);
    command
}

#[cfg(not(target_os = "macos"))]
fn command(title: &str, body: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["--app-name=qtask", "--", title, body]);
    command
}
