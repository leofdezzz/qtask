//! Tasks in the order they matter on a given day.

use chrono::NaiveDate;
use serde::Serialize;

use crate::lang::Lang;
use crate::task::Task;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Late,
    Today,
    Upcoming,
    Someday,
    Done,
}

impl Group {
    pub fn of(task: &Task, today: NaiveDate) -> Self {
        if task.is_done() {
            return Self::Done;
        }
        match task.due {
            Some(due) if due < today => Self::Late,
            Some(due) if due == today => Self::Today,
            Some(_) => Self::Upcoming,
            None => Self::Someday,
        }
    }

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Late => lang.pick("Late", "Atrasadas"),
            Self::Today => lang.pick("Today", "Hoy"),
            Self::Upcoming => lang.pick("Coming up", "Próximas"),
            Self::Someday => lang.pick("No date", "Sin fecha"),
            Self::Done => lang.pick("Done", "Hechas"),
        }
    }
}

/// By day, then the ones with a time in order, then the most urgent.
pub fn sort(tasks: Vec<Task>, today: NaiveDate) -> Vec<(Group, Task)> {
    let mut tasks: Vec<_> = tasks
        .into_iter()
        .map(|task| (Group::of(&task, today), task))
        .collect();
    tasks.sort_by(|(group_a, a), (group_b, b)| {
        group_a.cmp(group_b).then_with(|| {
            // The last completed first; all the pending ones are equal here.
            b.completed_at
                .cmp(&a.completed_at)
                .then_with(|| a.due.cmp(&b.due))
                .then_with(|| (a.time.is_none(), a.time).cmp(&(b.time.is_none(), b.time)))
                .then_with(|| b.priority.cmp(&a.priority))
                .then_with(|| a.id.cmp(&b.id))
        })
    });
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick;

    #[test]
    fn late_first_then_by_time_and_urgency() {
        let now = "2026-12-27T09:00:00".parse().unwrap();
        let tasks = [
            "Someday",
            "Friday 2027-01-01",
            "Today any time 2026-12-27",
            "Today urgent ! 2026-12-27",
            "Today at five 2026-12-27 17:00",
            "Today at ten 2026-12-27 10:00",
            "Late 2026-12-20",
        ];
        let tasks = tasks.iter().zip(1..).map(|(line, id)| {
            let new = quick::parse(line, now).into_task(None).unwrap();
            Task {
                id,
                title: new.title,
                project: None,
                priority: new.priority,
                due: new.due,
                time: new.time,
                repeat: None,
                tags: Default::default(),
                created_at: Default::default(),
                completed_at: None,
            }
        });
        let sorted = sort(tasks.collect(), now.date());
        let titles: Vec<_> = sorted.iter().map(|(_, task)| task.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Late",
                "Today at ten",
                "Today at five",
                "Today urgent",
                "Today any time",
                "Friday",
                "Someday"
            ]
        );
    }
}
