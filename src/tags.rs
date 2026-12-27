//! The tags of a task: a sorted set that ignores case and accents.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::text::fold;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tags(Vec<String>);

impl Tags {
    /// Adds a tag, unless it is already there with another spelling.
    pub fn insert(&mut self, tag: &str) {
        if let Err(position) = self.find(tag) {
            self.0.insert(position, tag.to_owned());
        }
    }

    pub fn remove(&mut self, tag: &str) {
        if let Ok(position) = self.find(tag) {
            self.0.remove(position);
        }
    }

    pub fn contains_all(&self, other: &Tags) -> bool {
        other.0.iter().all(|tag| self.find(tag).is_ok())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    pub fn join(&self, separator: &str) -> String {
        self.0.join(separator)
    }

    /// Where the tag is, or where it should be inserted.
    fn find(&self, tag: &str) -> Result<usize, usize> {
        let tag = fold(tag);
        self.0.binary_search_by(|other| fold(other).cmp(&tag))
    }
}

impl<S: AsRef<str>> FromIterator<S> for Tags {
    fn from_iter<I: IntoIterator<Item = S>>(tags: I) -> Self {
        let mut set = Self::default();
        for tag in tags {
            set.insert(tag.as_ref());
        }
        set
    }
}

/// `#bug #ui`
impl fmt::Display for Tags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, tag) in self.0.iter().enumerate() {
            let separator = if index == 0 { "" } else { " " };
            write!(f, "{separator}#{tag}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_a_sorted_set_that_ignores_case_and_accents() {
        let mut tags: Tags = ["ui", "Diseño", "bug", "DISENO", "ui"]
            .into_iter()
            .collect();
        assert_eq!(tags.to_string(), "#bug #Diseño #ui");
        tags.remove("diseño");
        tags.remove("missing");
        assert_eq!(tags.to_string(), "#bug #ui");
    }
}
