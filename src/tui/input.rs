//! A single-line text field.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Default)]
pub struct Input {
    text: String,
    /// Byte offset, always at a character boundary.
    cursor: usize,
}

impl Input {
    /// Starts with some text and the cursor at the end.
    pub fn new(text: String) -> Self {
        let cursor = text.len();
        Self { text, cursor }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The cursor position in terminal columns.
    pub fn cursor_column(&self) -> usize {
        self.text[..self.cursor].width()
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('a') => self.cursor = 0,
                KeyCode::Char('e') => self.cursor = self.text.len(),
                KeyCode::Char('u') => self.delete_back_to(0),
                KeyCode::Char('w') => self.delete_back_to(self.word_start()),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char(c) => {
                self.text.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            KeyCode::Backspace => self.delete_back_to(self.previous()),
            KeyCode::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.previous(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            _ => {}
        }
    }

    fn delete_back_to(&mut self, start: usize) {
        self.text.drain(start..self.cursor);
        self.cursor = start;
    }

    fn previous(&self) -> usize {
        let last = self.text[..self.cursor].chars().next_back();
        self.cursor - last.map_or(0, char::len_utf8)
    }

    fn next(&self) -> usize {
        let next = self.text[self.cursor..].chars().next();
        self.cursor + next.map_or(0, char::len_utf8)
    }

    fn word_start(&self) -> usize {
        let before = self.text[..self.cursor].trim_end();
        before.rfind(' ').map_or(0, |space| space + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(input: &mut Input, codes: &[KeyCode]) {
        for code in codes {
            input.on_key((*code).into());
        }
    }

    #[test]
    fn edits_in_the_middle_of_accented_text() {
        let mut input = Input::new("diseño".into());
        press(&mut input, &[KeyCode::Left, KeyCode::Backspace]);
        assert_eq!(input.text(), "diseo");
        press(&mut input, &[KeyCode::Char('ñ'), KeyCode::Delete]);
        assert_eq!(input.text(), "diseñ");
        assert_eq!(input.cursor_column(), 5);
        press(&mut input, &[KeyCode::Right, KeyCode::Delete]);
        assert_eq!(input.text(), "diseñ");
    }

    #[test]
    fn control_shortcuts_delete_words_and_lines() {
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let mut input = Input::new("fix the bug ".into());
        input.on_key(ctrl('w'));
        assert_eq!(input.text(), "fix the ");
        input.on_key(ctrl('u'));
        assert_eq!(input.text(), "");
    }
}
