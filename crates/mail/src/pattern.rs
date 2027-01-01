//! Fixed regular expressions, compiled once when first used.

use std::sync::OnceLock;

use regex::Regex;

/// A case-insensitive pattern. Every one is compiled by a test, so a mistake
/// in one fails the build's tests rather than a user's sync.
pub(crate) struct Pattern {
    source: &'static str,
    regex: OnceLock<Option<Regex>>,
}

impl Pattern {
    pub(crate) const fn new(source: &'static str) -> Self {
        Self {
            source,
            regex: OnceLock::new(),
        }
    }

    fn regex(&self) -> Option<&Regex> {
        self.regex
            .get_or_init(|| Regex::new(&format!("(?ix){}", self.source)).ok())
            .as_ref()
    }

    pub(crate) fn is_match(&self, text: &str) -> bool {
        self.regex().is_some_and(|regex| regex.is_match(text))
    }

    /// Where the first match starts.
    pub(crate) fn find(&self, text: &str) -> Option<usize> {
        self.regex()?.find(text).map(|found| found.start())
    }

    /// Where the first match ends.
    pub(crate) fn find_end(&self, text: &str) -> Option<usize> {
        self.regex()?.find(text).map(|found| found.end())
    }

    #[cfg(test)]
    pub(crate) fn compiles(&self) -> bool {
        self.regex().is_some()
    }
}
