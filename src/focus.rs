//! The focus timer: work, rest, and a long rest every fourth round.

use std::time::{Duration, Instant};

use crate::config::Lengths;

const ROUNDS_BEFORE_LONG_REST: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    Rest,
    LongRest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    Stopped,
    Running { ends: Instant },
    Paused { left: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    WorkDone,
    RestDone,
}

#[derive(Debug, Clone)]
pub struct Focus {
    pub phase: Phase,
    /// What it is for, in the user's words.
    pub task: Option<String>,
    /// Rounds finished today.
    pub done: u32,
    /// A rest is over and the panel is asking for the next round.
    pub calling: bool,
    clock: Clock,
    work: Duration,
    rest: Duration,
    long_rest: Duration,
}

impl Focus {
    pub fn new(lengths: Lengths, done: u32) -> Self {
        let minutes = |amount: u32| Duration::from_secs(u64::from(amount.max(1)) * 60);
        Self {
            phase: Phase::Work,
            task: None,
            done,
            calling: false,
            clock: Clock::Stopped,
            work: minutes(lengths.work),
            rest: minutes(lengths.rest),
            long_rest: minutes(lengths.long_rest),
        }
    }

    pub fn length(&self) -> Duration {
        match self.phase {
            Phase::Work => self.work,
            Phase::Rest => self.rest,
            Phase::LongRest => self.long_rest,
        }
    }

    pub fn left(&self, now: Instant) -> Duration {
        match self.clock {
            Clock::Stopped => self.length(),
            Clock::Running { ends } => ends.saturating_duration_since(now),
            Clock::Paused { left } => left,
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.clock, Clock::Running { .. })
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.clock, Clock::Paused { .. })
    }

    /// Time worked today, counting only finished rounds.
    pub fn worked(&self) -> Duration {
        self.work * self.done
    }

    /// Starts, pauses or resumes.
    pub fn toggle(&mut self, now: Instant) {
        self.calling = false;
        self.clock = if self.is_running() {
            Clock::Paused {
                left: self.left(now),
            }
        } else {
            Clock::Running {
                ends: now + self.left(now),
            }
        };
    }

    /// Goes to the next phase and starts it. A skipped round does not count.
    pub fn skip(&mut self, now: Instant) {
        self.calling = false;
        self.phase = match self.phase {
            Phase::Work => Phase::Rest,
            Phase::Rest | Phase::LongRest => Phase::Work,
        };
        self.start(now);
    }

    /// Starts a new round for a task, dropping the one in progress.
    pub fn start_task(&mut self, title: String, now: Instant) {
        self.stop();
        self.task = Some(title);
        self.start(now);
    }

    pub fn stop(&mut self) {
        self.calling = false;
        self.task = None;
        self.phase = Phase::Work;
        self.clock = Clock::Stopped;
    }

    /// Call it often; it reports each ending once. Rests start on their own, work does not.
    pub fn tick(&mut self, now: Instant) -> Option<Event> {
        let Clock::Running { ends } = self.clock else {
            return None;
        };
        if now < ends {
            return None;
        }
        if self.phase == Phase::Work {
            self.done += 1;
            self.phase = if self.done.is_multiple_of(ROUNDS_BEFORE_LONG_REST) {
                Phase::LongRest
            } else {
                Phase::Rest
            };
            self.start(now);
            Some(Event::WorkDone)
        } else {
            self.phase = Phase::Work;
            self.clock = Clock::Stopped;
            self.calling = true;
            Some(Event::RestDone)
        }
    }

    fn start(&mut self, now: Instant) {
        self.clock = Clock::Running {
            ends: now + self.length(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn a_round_leads_to_a_rest_and_then_waits() {
        let now = Instant::now();
        let mut focus = Focus::new(Lengths::default(), 0);
        assert_eq!(focus.tick(now), None);

        focus.toggle(now);
        assert_eq!(focus.tick(now + 24 * MINUTE), None);
        assert_eq!(focus.tick(now + 25 * MINUTE), Some(Event::WorkDone));
        assert_eq!((focus.phase, focus.done), (Phase::Rest, 1));
        assert!(focus.is_running());

        assert_eq!(focus.tick(now + 30 * MINUTE), Some(Event::RestDone));
        assert_eq!(focus.phase, Phase::Work);
        assert!(focus.calling && !focus.is_running());
        assert_eq!(focus.tick(now + 31 * MINUTE), None);
    }

    #[test]
    fn a_pause_keeps_the_time_left() {
        let now = Instant::now();
        let mut focus = Focus::new(Lengths::default(), 0);
        focus.toggle(now);
        focus.toggle(now + 10 * MINUTE);
        assert_eq!(focus.left(now + 60 * MINUTE), 15 * MINUTE);
        focus.toggle(now + 60 * MINUTE);
        assert_eq!(focus.left(now + 61 * MINUTE), 14 * MINUTE);
    }

    #[test]
    fn the_fourth_rest_is_long_and_skipping_does_not_count() {
        let now = Instant::now();
        let mut focus = Focus::new(Lengths::default(), 3);
        focus.toggle(now);
        focus.tick(now + 25 * MINUTE);
        assert_eq!(focus.phase, Phase::LongRest);

        focus.skip(now);
        focus.skip(now);
        assert_eq!((focus.phase, focus.done), (Phase::Rest, 4));
    }
}
