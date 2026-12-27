//! End-to-end tests of the web page and `qtask connect`, over real connections.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

/// Stops the program at the end of the test, also if it fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Web {
    dir: TempDir,
    url: String,
    key: String,
    _server: Running,
}

fn qtask(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_qtask"));
    for variable in ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "HOME", "APPDATA"] {
        command.env(variable, dir.join("home"));
    }
    command.env("QTASK_DB", dir.join("qtask.db"));
    command.current_dir(dir).stdin(Stdio::null());
    command
}

impl Web {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut server = qtask(dir.path())
            .args(["web", "--no-open"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(server.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().strip_prefix("qtask is at ").unwrap();
        let (url, key) = address.split_once("/#").unwrap();
        Self {
            dir,
            url: url.to_owned(),
            key: key.to_owned(),
            _server: Running(server),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into()
    }

    fn state(&self) -> Value {
        let mut response = Self::agent()
            .get(format!("{}/api/state", self.url))
            .header("X-Key", &self.key)
            .call()
            .unwrap();
        assert_eq!(response.status(), 200);
        response.body_mut().read_json().unwrap()
    }

    fn send(&self, path: &str, body: Value) -> (u16, Value) {
        let mut response = Self::agent()
            .post(format!("{}/api/{path}", self.url))
            .header("X-Key", &self.key)
            .send_json(body)
            .unwrap();
        let status = response.status().as_u16();
        (status, response.body_mut().read_json().unwrap())
    }

    /// Sends something that has to work and returns the new state.
    fn ok(&self, path: &str, body: Value) -> Value {
        let (status, value) = self.send(path, body);
        assert_eq!(status, 200, "{path}: {value}");
        value
    }
}

fn titles(state: &Value, list: &str) -> Vec<String> {
    let tasks = state[list].as_array().unwrap();
    let titles = tasks.iter().map(|task| task["title"].as_str().unwrap());
    titles.map(str::to_owned).collect()
}

#[test]
fn the_page_is_public_but_the_data_needs_the_key() {
    let web = Web::start();
    let agent = Web::agent();
    for (path, kind) in [
        ("/", "text/html"),
        ("/app.js", "text/javascript"),
        ("/dom.js", "text/javascript"),
        ("/system.js", "text/javascript"),
        ("/app.css", "text/css"),
        ("/icon.svg", "image/svg+xml"),
        ("/barlow-400.woff2", "font/woff2"),
    ] {
        let mut response = agent.get(format!("{}{path}", web.url)).call().unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let header = response.headers()["content-type"]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(header.starts_with(kind), "{path}: {header}");
        let body = response.body_mut().read_to_vec().unwrap();
        assert!(!body.is_empty(), "{path} is empty");
        let key = web.key.as_bytes();
        assert!(
            !body.windows(key.len()).any(|part| part == key),
            "{path} has the key"
        );
    }
    for key in ["", "wrong"] {
        let request = agent.get(format!("{}/api/state", web.url));
        let response = request.header("X-Key", key).call().unwrap();
        assert_eq!(response.status(), 401);
    }
    let request = agent.post(format!("{}/api/add", web.url));
    assert_eq!(
        request.send_json(json!({ "text": "x" })).unwrap().status(),
        401
    );
}

#[test]
fn tasks_can_be_managed_and_share_the_database() {
    let web = Web::start();
    let state = web.ok(
        "add",
        json!({ "text": "Call the bank tomorrow at 16:00 @home\nBuy bread" }),
    );
    assert_eq!(titles(&state, "tasks"), ["Call the bank", "Buy bread"]);
    let bank = &state["tasks"][0];
    assert_eq!(
        (&bank["group"], &bank["project"]),
        (&json!("upcoming"), &json!("home"))
    );
    let id = bank["id"].as_i64().unwrap();

    // The line to edit it gives the same task back.
    let line = bank["line"].as_str().unwrap().replace("bank", "insurance");
    let state = web.ok("edit", json!({ "id": id, "text": line }));
    assert_eq!(state["tasks"][0]["title"], "Call the insurance");
    assert_eq!(state["tasks"][0]["time"], "16:00");
    let state = web.ok("move", json!({ "id": id, "due": null }));
    assert_eq!(state["tasks"][0]["time"], Value::Null);

    let state = web.ok("done", json!({ "id": id }));
    assert_eq!(titles(&state, "tasks"), ["Buy bread"]);
    assert_eq!(titles(&state, "done"), ["Call the insurance"]);
    let state = web.ok("undo", json!({}));
    assert_eq!(titles(&state, "done").len(), 0);

    let list = qtask(web.dir.path()).arg("list").output().unwrap();
    let list = String::from_utf8(list.stdout).unwrap();
    assert!(list.contains("Call the insurance"), "{list}");
    let added = qtask(web.dir.path())
        .args(["add", "From the terminal"])
        .status();
    assert!(added.unwrap().success());
    assert_eq!(titles(&web.state(), "tasks").len(), 3);
}

#[test]
fn a_line_is_explained_before_saving_it() {
    let web = Web::start();
    let preview = web.ok(
        "parse",
        json!({ "text": "Pay rent every month on jan 31 ! #money" }),
    );
    assert_eq!(preview["title"], "Pay rent");
    assert_eq!(preview["repeats"], "every month");
    assert_eq!(preview["priority"], "high");
    assert!(preview["when"].as_str().unwrap().contains("31 Jan"));
    assert!(titles(&web.state(), "tasks").is_empty());
}

#[test]
fn mistakes_are_explained() {
    let web = Web::start();
    for (path, body) in [
        ("add", json!({ "text": "  " })),
        ("add", json!({ "wrong": 1 })),
        ("done", json!({ "id": 99 })),
        ("undo", json!({})),
        ("focus", json!({ "action": "dance" })),
        ("machine", json!({ "cpu": 1 })),
        ("nothing", json!({})),
    ] {
        let (status, value) = web.send(path, body);
        assert_eq!(status, 400, "{path}");
        assert!(!value["error"].as_str().unwrap().is_empty(), "{path}");
    }
}

#[test]
fn focus_and_note_work() {
    let web = Web::start();
    let state = web.ok("focus", json!({ "action": "start", "task": "Write" }));
    assert_eq!(
        (&state["focus"]["running"], &state["focus"]["task"]),
        (&json!(true), &json!("Write"))
    );
    let state = web.ok("focus", json!({ "action": "toggle" }));
    assert_eq!(state["focus"]["paused"], true);
    let state = web.ok("note", json!({ "text": "One\nTwo\n" }));
    assert_eq!(state["note"], "One\nTwo");
}

#[test]
fn a_connected_machine_shows_how_it_is_doing() {
    let web = Web::start();
    let address = format!("{}/#{}", web.url, web.key);
    let other = tempfile::tempdir().unwrap();

    let refused = qtask(other.path())
        .args(["connect", &format!("{}/#wrong", web.url)])
        .stderr(Stdio::null())
        .status();
    assert!(!refused.unwrap().success());

    let agent = qtask(other.path())
        .args(["connect", &address])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let _agent = Running(agent);

    let start = Instant::now();
    let machine = loop {
        let state = web.state();
        let machines = state["machines"].as_array().unwrap();
        if let Some(machine) = machines.iter().find(|machine| machine["local"] == false) {
            break machine.clone();
        }
        assert!(start.elapsed().as_secs() < 30, "it never connected");
        thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(machine["silent"], false);
    assert!(machine["snapshot"]["memory"]["total"].as_u64().unwrap() > 0);

    let name = &machine["snapshot"]["name"];
    let history = web.ok("history", json!({ "name": name, "local": false }));
    assert_eq!(history[0].as_array().unwrap().len(), 9);
}
