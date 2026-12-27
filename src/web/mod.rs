//! The page to use qtask from a browser, on this machine or on another one of the network.
//!
//! The files of the page are the same for everyone. All the data needs the key.

use std::io::Read;
use std::net::{IpAddr, UdpSocket};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail, ensure};
use chrono::{Local, NaiveDate};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, StatusCode};

use crate::agenda::{self, Group};
use crate::focus::Phase;
use crate::lang::Lang;
use crate::quick;
use crate::shared::{Shared, State};
use crate::store::Store;
use crate::system::{Episode, Machine, Snapshot};
use crate::task::{Filter, Task};

const WORKERS: usize = 4;
const MAX_BODY: u64 = 256 * 1024;
/// How many completed tasks the page shows.
const MAX_DONE: usize = 50;

/// Path, type and content of each file of the page.
const FILES: [(&str, &str, &[u8]); 9] = [
    (
        "/",
        "text/html; charset=utf-8",
        include_bytes!("page/index.html"),
    ),
    (
        "/app.css",
        "text/css; charset=utf-8",
        include_bytes!("page/app.css"),
    ),
    (
        "/app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("page/app.js"),
    ),
    (
        "/dom.js",
        "text/javascript; charset=utf-8",
        include_bytes!("page/dom.js"),
    ),
    (
        "/system.js",
        "text/javascript; charset=utf-8",
        include_bytes!("page/system.js"),
    ),
    (
        "/icon.svg",
        "image/svg+xml",
        include_bytes!("page/icon.svg"),
    ),
    (
        "/barlow-400.woff2",
        "font/woff2",
        include_bytes!("page/barlow-400.woff2"),
    ),
    (
        "/barlow-500.woff2",
        "font/woff2",
        include_bytes!("page/barlow-500.woff2"),
    ),
    (
        "/barlow-600.woff2",
        "font/woff2",
        include_bytes!("page/barlow-600.woff2"),
    ),
];

/// Who can reach the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    ThisMachine,
    Network,
}

pub struct Server {
    http: Arc<tiny_http::Server>,
    port: u16,
}

impl Server {
    /// With port 0, the system chooses a free one.
    pub fn start(reach: Reach, port: u16, shared: &Shared) -> Result<Self> {
        let host = match reach {
            Reach::ThisMachine => "127.0.0.1",
            Reach::Network => "0.0.0.0",
        };
        let http = tiny_http::Server::http((host, port))
            .map_err(|error| anyhow!("cannot use port {port}: {error}"))?;
        let port = http.server_addr().to_ip().map_or(port, |addr| addr.port());
        let http = Arc::new(http);
        let store = Arc::new(Mutex::new(Store::open(&shared.db)?));
        for _ in 0..WORKERS {
            let http = Arc::clone(&http);
            let api = Api {
                shared: shared.clone(),
                store: Arc::clone(&store),
            };
            thread::spawn(move || {
                // `recv` fails when the server is told to stop.
                while let Ok(request) = http.recv() {
                    api.answer(request);
                }
            });
        }
        Ok(Self { http, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Each call wakes up one worker.
        for _ in 0..WORKERS {
            self.http.unblock();
        }
    }
}

/// The address of this machine in the local network. Connecting a UDP socket sends nothing.
pub fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:53").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// The key goes after `#`, a part of the address that browsers never send.
pub fn address(host: &str, port: u16, key: &str) -> String {
    format!("http://{host}:{port}/#{key}")
}

struct Api {
    shared: Shared,
    store: Arc<Mutex<Store>>,
}

#[derive(Deserialize)]
struct Text {
    text: String,
    /// The one on screen, for the lines that name none.
    project: Option<String>,
}

#[derive(Deserialize)]
struct Id {
    id: i64,
}

#[derive(Deserialize)]
struct Edit {
    id: i64,
    text: String,
}

#[derive(Deserialize)]
struct Move {
    id: i64,
    due: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct FocusOn {
    action: String,
    task: Option<String>,
}

#[derive(Deserialize)]
struct Name {
    name: String,
    local: bool,
}

impl Api {
    fn answer(&self, mut request: Request) {
        let path = request.url().split('?').next().unwrap_or("/").to_owned();
        if *request.method() == Method::Get
            && let Some((_, kind, content)) = FILES.iter().find(|(name, ..)| *name == path)
        {
            let response = Response::from_data(*content)
                .with_header(header("Content-Type", kind))
                .with_header(header("Cache-Control", "no-cache"))
                .with_header(header("X-Content-Type-Options", "nosniff"))
                .with_header(header("Referrer-Policy", "no-referrer"))
                .with_header(header(
                    "Content-Security-Policy",
                    "default-src 'self'; img-src 'self' data:; frame-ancestors 'none'",
                ));
            let _ = request.respond(response);
            return;
        }

        let key = self.shared.lock().config.web.key.clone();
        let (status, body) = if find(&request, "X-Key").is_none_or(|sent| sent != key) {
            // Slows down anyone guessing.
            thread::sleep(Duration::from_millis(500));
            (401, json!({ "error": "wrong key" }))
        } else {
            match self.handle(&mut request, &path) {
                Ok(value) => (200, value),
                Err(error) => (400, json!({ "error": format!("{error:#}") })),
            }
        };
        let response = Response::from_string(body.to_string())
            .with_status_code(StatusCode(status))
            .with_header(header("Content-Type", "application/json"))
            .with_header(header("Cache-Control", "no-store"));
        // The other end may have left already.
        let _ = request.respond(response);
    }

    fn handle(&self, request: &mut Request, path: &str) -> Result<Value> {
        // Without a language of its own, qtask speaks the one of the browser.
        let lang = {
            let state = self.shared.lock();
            match (state.config.language.0.as_str(), find(request, "X-Lang")) {
                ("en" | "es", _) | (_, None) => state.lang,
                (_, Some(lang)) => Lang::new(lang),
            }
        };
        if *request.method() == Method::Get {
            ensure!(path == "/api/state", "not found");
            return self.state(lang);
        }

        let mut body = Vec::new();
        request.as_reader().take(MAX_BODY).read_to_end(&mut body)?;
        match path {
            "/api/parse" => return Ok(preview(parse(&body)?, lang)),
            "/api/history" => {
                let Name { name, local } = parse(&body)?;
                let state = self.shared.lock();
                let machine = state.machines.get(&name, local);
                return Ok(json!(machine.map(|machine| &machine.history)));
            }
            "/api/machine" => {
                let snapshot: Snapshot = parse(&body)?;
                ensure!(!snapshot.name.is_empty(), "the machine needs a name");
                self.shared.lock().receive(snapshot, false);
                return Ok(json!({}));
            }
            "/api/note" => {
                let note = parse::<Text>(&body)?.text;
                self.shared.lock().set_note(&note)?;
            }
            "/api/focus" => self.focus(parse(&body)?)?,
            _ => self.change_tasks(path, &body)?,
        }
        self.state(lang)
    }

    fn change_tasks(&self, path: &str, body: &[u8]) -> Result<()> {
        let mut store = self.store();
        match path {
            "/api/add" => {
                let now = Local::now().naive_local();
                let Text { text, project } = parse(body)?;
                let tasks: Vec<_> = text
                    .lines()
                    .filter_map(|line| quick::parse(line, now).into_task(project.clone()))
                    .collect();
                ensure!(!tasks.is_empty(), "the task needs a title");
                store.add(&tasks)?;
            }
            "/api/edit" => {
                let Edit { id, text } = parse(body)?;
                let current = store.get(id)?;
                let new = quick::parse(&text, Local::now().naive_local()).into_task(None);
                let new = new.ok_or_else(|| anyhow!("the task needs a title"))?;
                store.update(&current.with(new))?;
            }
            "/api/move" => {
                let Move { id, due } = parse(body)?;
                let current = store.get(id)?;
                store.update(&Task { due, ..current })?;
            }
            "/api/done" => drop(store.complete(&[parse::<Id>(body)?.id])?),
            "/api/reopen" => drop(store.reopen(&[parse::<Id>(body)?.id])?),
            "/api/delete" => drop(store.remove(&[parse::<Id>(body)?.id])?),
            "/api/undo" => {
                ensure!(store.undo()?.is_some(), "there is nothing to undo");
            }
            _ => bail!("not found"),
        }
        Ok(())
    }

    fn focus(&self, FocusOn { action, task }: FocusOn) -> Result<()> {
        let focus = &mut self.shared.lock().focus;
        let now = Instant::now();
        match (action.as_str(), task) {
            ("start", Some(task)) => focus.start_task(task, now),
            ("toggle", _) => focus.toggle(now),
            ("skip", _) => focus.skip(now),
            ("stop", _) => focus.stop(),
            _ => bail!("unknown action"),
        }
        Ok(())
    }

    fn state(&self, lang: Lang) -> Result<Value> {
        let today = Local::now().date_naive();
        let (tasks, mut done, tags) = {
            let store = self.store();
            let all = store.list(&Filter::default())?;
            let (done, pending): (Vec<_>, Vec<_>) = all.into_iter().partition(Task::is_done);
            (pending, done, store.tags()?)
        };
        done.sort_by_key(|task| std::cmp::Reverse(task.completed_at));
        done.truncate(MAX_DONE);
        let row = |(group, task)| task_row(group, task, today, lang);

        let state = self.shared.lock();
        let now = Instant::now();
        let machines: Vec<_> = state
            .machines
            .iter()
            .map(|machine| machine_row(machine, now, lang))
            .collect();
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "language": lang.code(),
            "date": lang.long_date(today),
            "today": today,
            "tasks": agenda::sort(tasks, today).into_iter().map(row).collect::<Vec<_>>(),
            "done": agenda::sort(done, today).into_iter().map(row).collect::<Vec<_>>(),
            "tags": tags,
            "focus": focus_row(&state, now),
            "note": state.saved.note,
            "machines": machines,
        }))
    }

    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(body)?)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("the headers are fixed and valid")
}

/// A header of its own also stops other web pages: browsers do not let them send it here.
fn find<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut headers = request.headers().iter();
    let header = headers.find(|header| header.field.equiv(name))?;
    Some(header.value.as_str())
}

/// What a line means, before saving it.
fn preview(Text { text, project }: Text, lang: Lang) -> Value {
    let now = Local::now().naive_local();
    let quick = quick::parse(&text, now);
    let mut value = json!(quick);
    value["project"] = json!(quick.project_choice.clone().unwrap_or(project));
    value["when"] = json!(quick.due.map(|due| lang.exact_date(due, now.date())));
    value["repeats"] = json!(quick.repeat.map(|repeat| repeat.describe(lang)));
    value
}

fn task_row(group: Group, task: Task, today: NaiveDate, lang: Lang) -> Value {
    let mut value = json!(task);
    value["group"] = json!(group);
    value["when"] = json!(lang.when(&task, today));
    value["repeats"] = json!(task.repeat.map(|repeat| repeat.describe(lang)));
    value["line"] = json!(quick::format(&task));
    value
}

fn focus_row(state: &State, now: Instant) -> Value {
    let focus = &state.focus;
    json!({
        "phase": match focus.phase {
            Phase::Work => "work",
            Phase::Rest => "rest",
            Phase::LongRest => "long_rest",
        },
        "task": focus.task,
        "left": focus.left(now).as_secs_f32().ceil(),
        "length": focus.length().as_secs(),
        "running": focus.is_running(),
        "paused": focus.is_paused(),
        "calling": focus.calling,
        "done": focus.done,
    })
}

fn machine_row(machine: &Machine, now: Instant, lang: Lang) -> Value {
    let episode = |episode: &Episode| {
        json!({
            "title": episode.title(lang),
            "detail": episode.detail(lang),
            "started": episode.started.format("%H:%M").to_string(),
            "ended": episode.ended.map(|end| end.format("%H:%M").to_string()),
        })
    };
    json!({
        "local": machine.is_local,
        "silent": machine.is_silent(now),
        "summary": machine.summary(now, lang),
        "at": machine.seen_at.timestamp(),
        "episodes": machine.episodes.iter().map(episode).collect::<Vec<_>>(),
        "snapshot": machine.snapshot,
    })
}
