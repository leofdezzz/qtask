//! Text clean-up, and matching that ignores case and accents: "busqueda" finds "Búsqueda".

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Lowercases and strips accents. Two strings that fold alike are "the same" to the user.
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether every word of `query` appears somewhere in `text`.
pub fn matches(text: &str, query: &str) -> bool {
    let text = fold(text);
    fold(query)
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// Every task takes one line, so newlines and control codes become spaces.
/// Returns `None` when there is nothing left.
pub fn one_line(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Prints a line from a command that keeps running. If nobody reads it any more, the command goes
/// on: `println!` would stop it.
pub fn say(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_removes_what_would_break_the_output() {
        assert_eq!(
            one_line("  two\n\tlines \x1b[31m").unwrap(),
            "two lines [31m"
        );
        assert_eq!(one_line(" \n "), None);
    }

    #[test]
    fn fold_ignores_case_and_accents() {
        assert_eq!(fold("Búsqueda RÁPIDA"), "busqueda rapida");
        assert_eq!(fold("DISEÑO"), fold("diseño"));
    }

    #[test]
    fn matches_needs_every_word_in_any_order() {
        assert!(matches("Fix the login bug", "bug login"));
        assert!(!matches("Fix the login bug", "login crash"));
    }

    #[test]
    fn an_empty_query_matches_everything() {
        assert!(matches("anything", ""));
    }
}
