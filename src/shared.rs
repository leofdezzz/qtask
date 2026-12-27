//! What the panel and the web page show besides the tasks. The keyboard, the web server and the
//! background threads share it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime};

use crate::config::{Config, Saved};
use crate::focus::{Event, Focus};
use crate::lang::Lang;
use crate::notify;
use crate::store::Store;
use crate::system::{self, Machines, Power, Sampler, Snapshot};
use crate::task::Filter;
use crate::weather::{self, Weather};

const WEATHER_EVERY: Duration = Duration::from_secs(15 * 60);
const WEATHER_RETRY: Duration = Duration::from_secs(60);
const MESSAGE_TIME: Duration = Duration::from_secs(6);

pub struct State {
    pub config: Config,
    pub lang: Lang,
    pub saved: Saved,
    pub focus: Focus,
    pub weather: Option<Weather>,
    pub weather_error: Option<String>,
    weather_due: Instant,
    pub power: Power,
    /// `None` until the first check; then `Some(None)` means no internet.
    pub latency: Option<Option<Duration>>,
    pub machines: Machines,
    message: Option<(String, Instant)>,
}

impl State {
    pub fn new(config: Config, saved: Saved) -> Self {
        let today = Local::now().date_naive();
        let done = if saved.day == Some(today) {
            saved.rounds
        } else {
            0
        };
        Self {
            lang: config.lang(),
            focus: Focus::new(config.focus, done),
            machines: Machines::new(config.limits),
            config,
            saved,
            weather: None,
            weather_error: None,
            weather_due: Instant::now(),
            power: Power::default(),
            latency: None,
            message: None,
        }
    }

    /// Shows a text at the bottom of the panel for a few seconds.
    pub fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now() + MESSAGE_TIME));
    }

    pub fn message(&self, now: Instant) -> Option<&str> {
        let (text, until) = self.message.as_ref()?;
        (now < *until).then_some(text)
    }

    /// Moves the timer, and starts the count again after midnight.
    fn tick(&mut self, now: Instant, today: NaiveDate) -> Option<Event> {
        if self.saved.day != Some(today) {
            self.saved.day = Some(today);
            self.saved.rounds = 0;
            self.focus.done = 0;
        }
        let event = self.focus.tick(now);
        if event == Some(Event::WorkDone) {
            self.saved.rounds = self.focus.done;
            // Losing the count is not worth interrupting the panel.
            let _ = self.saved.save();
        }
        event
    }

    pub fn set_note(&mut self, note: &str) -> Result<()> {
        self.saved.note = note.trim().to_owned();
        self.saved.save()
    }

    /// Saves a measurement and warns about the problems that start with it.
    pub fn receive(&mut self, snapshot: Snapshot, is_local: bool) {
        let name = snapshot.name.clone();
        let started = self
            .machines
            .receive(snapshot, is_local, Instant::now(), Local::now());
        for problem in started {
            let title = format!("{name}: {}", problem.title(self.lang));
            let detail = problem.detail(self.lang);
            notify::send(&title, &detail);
            self.say(format!("{title}, {detail}"));
        }
    }
}

#[derive(Clone)]
pub struct Shared {
    state: Arc<Mutex<State>>,
    /// The database, to open it from each thread.
    pub db: PathBuf,
}

impl Shared {
    pub fn new(state: State, db: PathBuf) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
            db,
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Moves the timer and notifies its endings. Returns whether something has just ended.
    pub fn tick(&self) -> bool {
        let mut state = self.lock();
        let Some(event) = state.tick(Instant::now(), Local::now().date_naive()) else {
            return false;
        };
        let (title, body) = match event {
            Event::WorkDone => state.lang.pick(
                ("Time for a break", "You have finished a focus round."),
                ("Descansa", "Has terminado un rato de foco."),
            ),
            Event::RestDone => state.lang.pick(
                ("The break is over", "Another round?"),
                ("Se acabó el descanso", "¿Otra ronda?"),
            ),
        };
        notify::send(title, body);
        true
    }

    /// Slow, because it asks another server.
    pub fn set_place(&self, name: &str) -> Result<String> {
        let lang = self.lock().lang;
        let place = weather::find(name, lang)?;
        let name = place.name.clone();
        let mut state = self.lock();
        state.config.weather = Some(place);
        state.weather = None;
        state.weather_error = None;
        state.weather_due = Instant::now();
        state.config.save()?;
        Ok(name)
    }

    fn refresh_weather(&self) {
        let place = {
            let state = self.lock();
            match &state.config.weather {
                Some(place) if Instant::now() >= state.weather_due => place.clone(),
                _ => return,
            }
        };
        let result = weather::fetch(&place);
        let mut state = self.lock();
        if state.config.weather.as_ref() != Some(&place) {
            return;
        }
        match result {
            Ok(weather) => {
                state.weather = Some(weather);
                state.weather_error = None;
                state.weather_due = Instant::now() + WEATHER_EVERY;
            }
            Err(error) => {
                state.weather_error = Some(format!("{error:#}"));
                state.weather_due = Instant::now() + WEATHER_RETRY;
            }
        }
    }

    /// Notifies the tasks whose time comes between two moments.
    fn remind(&self, store: &Store, from: NaiveDateTime, to: NaiveDateTime) -> Result<()> {
        let due = store.list(&Filter {
            done: Some(false),
            due_by: Some(to.date()),
            ..Filter::default()
        })?;
        for task in due {
            if task
                .moment()
                .is_some_and(|moment| from < moment && moment <= to)
            {
                let time = to.format("%H:%M");
                notify::send(&task.title, &time.to_string());
                self.lock().say(format!("{time}  {}", task.title));
            }
        }
        Ok(())
    }

    /// Measures this machine and reminds the tasks, for as long as the program runs.
    pub fn watch(&self) -> Result<()> {
        let mut sampler = Sampler::new()?;
        let shared = self.clone();
        every(system::PERIOD, move || {
            let snapshot = sampler.sample();
            let power = system::power();
            let mut state = shared.lock();
            state.power = power;
            state.receive(snapshot, true);
        });

        let shared = self.clone();
        let store = Store::open(&self.db)?;
        let mut last = Local::now().naive_local();
        every(Duration::from_secs(5), move || {
            let now = Local::now().naive_local();
            // It will be tried again with the next one.
            if shared.remind(&store, last, now).is_ok() {
                last = now;
            }
        });
        Ok(())
    }

    /// The weather and the connection, which only the panel shows.
    pub fn watch_outside(&self) {
        let shared = self.clone();
        every(Duration::from_secs(1), move || shared.refresh_weather());
        let shared = self.clone();
        every(Duration::from_secs(5), move || {
            let latency = system::latency();
            shared.lock().latency = Some(latency);
        });
    }
}

fn every(pause: Duration, mut work: impl FnMut() + Send + 'static) {
    thread::spawn(move || {
        loop {
            work();
            thread::sleep(pause);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_day_starts_from_zero() {
        let yesterday = Local::now().date_naive().pred_opt();
        let saved = Saved {
            day: yesterday,
            rounds: 7,
            ..Saved::default()
        };
        let mut state = State::new(Config::default(), saved);
        assert_eq!(state.focus.done, 0);
        state.focus.done = 3;
        let tomorrow = Local::now().date_naive().succ_opt().unwrap();
        state.tick(Instant::now(), tomorrow);
        assert_eq!((state.focus.done, state.saved.rounds), (0, 0));
    }
}
