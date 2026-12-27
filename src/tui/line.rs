//! A whole task in one line, with the same syntax as `qtask add`:
//! `Fix the login -p api -P high -d fri -t bug`.

use clap::Parser;

use crate::cli::AddArgs;
use crate::task::Task;

#[derive(Parser)]
#[command(no_binary_name = true, disable_help_flag = true)]
struct TaskLine {
    #[command(flatten)]
    args: AddArgs,
}

pub fn parse(line: &str) -> Result<AddArgs, String> {
    match TaskLine::try_parse_from(split(line)) {
        Ok(line) => Ok(line.args),
        // Only the first paragraph: the rest is advice about the command line.
        Err(err) => {
            let message = err.to_string();
            let lines = message.lines().map(str::trim);
            let first: Vec<_> = lines.take_while(|line| !line.is_empty()).collect();
            Err(first.join(" ").trim_start_matches("error: ").to_owned())
        }
    }
}

/// The line that `parse` would turn into this same task.
pub fn format(task: &Task) -> String {
    let words: Vec<String> = task.title.split(' ').map(quote).collect();
    let title = words.join(" ");

    let mut options = format!("-P {}", task.priority);
    if let Some(project) = &task.project {
        options += &format!(" -p {}", quote(project));
    }
    if let Some(due) = task.due {
        options += &format!(" -d {due}");
    }
    if !task.tags.is_empty() {
        options += &format!(" -t {}", quote(&task.tags.join(",")));
    }

    if words.iter().any(|word| word.starts_with('-')) {
        format!("{options} -- {title}")
    } else {
        format!("{title} {options}")
    }
}

/// Splits by spaces. Quotes only group words when they are around them, so that
/// `don't` and `#12` can be typed as they are, unlike in a shell.
fn split(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = line.trim_start();
    while let Some(first) = rest.chars().next() {
        let quoted = matches!(first, '"' | '\'')
            .then(|| closing_quote(&rest[1..], first))
            .flatten();
        let (word, after) = match quoted {
            Some(end) => (&rest[1..=end], &rest[end + 2..]),
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        words.push(word.to_owned());
        rest = after.trim_start();
    }
    words
}

/// A quote closes the group only at the end of a word.
fn closing_quote(text: &str, quote: char) -> Option<usize> {
    text.match_indices(quote)
        .map(|(index, _)| index)
        .find(|index| {
            let next = text[index + 1..].chars().next();
            next.is_none_or(char::is_whitespace)
        })
}

/// Adds quotes to what `split` would break or strip. A leading quote always needs them,
/// because it could pair up with another one later in the line.
fn quote(value: &str) -> String {
    if !value.contains(char::is_whitespace) && !value.starts_with(['"', '\'']) {
        return value.to_owned();
    }
    let double = format!("\"{value}\"");
    if split(&double) == [value] {
        double
    } else {
        format!("'{value}'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Priority;

    fn task(title: &str) -> Task {
        Task {
            id: 1,
            title: title.into(),
            project: None,
            priority: Priority::Medium,
            due: None,
            tags: Default::default(),
            created_at: Default::default(),
            completed_at: None,
        }
    }

    #[test]
    fn splits_words_and_quoted_groups() {
        assert_eq!(split("  fix #12  don't "), ["fix", "#12", "don't"]);
        assert_eq!(split("a -p \"my api\" b"), ["a", "-p", "my api", "b"]);
        assert_eq!(split("5\" screen \"open"), ["5\"", "screen", "\"open"]);
        assert!(split("   ").is_empty());
    }

    #[test]
    fn formatting_and_parsing_a_task_gives_it_back() {
        let full = Task {
            project: Some("my api".into()),
            priority: Priority::High,
            due: "2027-01-15".parse().ok(),
            tags: ["bug", "ui"].into_iter().collect(),
            ..task("Fix login")
        };
        let mut tasks = vec![full];
        for title in [
            "Fix #12",
            "don't \"quote\" me",
            "\"it's\" fine",
            "remove --force and -x",
            "a - b -- c",
            "\" ' \"\"",
        ] {
            tasks.push(task(title));
        }

        for expected in tasks {
            let line = format(&expected);
            let parsed = parse(&line).unwrap().into_task(None);
            assert_eq!(parsed.title, expected.title, "{line}");
            assert_eq!(parsed.project, expected.project, "{line}");
            assert_eq!(parsed.priority, expected.priority, "{line}");
            assert_eq!(parsed.due, expected.due, "{line}");
            assert_eq!(parsed.tags, expected.tags, "{line}");
        }
    }

    #[test]
    fn errors_fit_in_one_line() {
        for line in ["-p api", "Task -d someday", "Task -P urgent", "Task --nope"] {
            let error = parse(line).unwrap_err();
            assert!(!error.contains('\n') && !error.is_empty(), "{error:?}");
        }
    }
}
