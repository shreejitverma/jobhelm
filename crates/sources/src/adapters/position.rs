//! Reads a list in pages by position, without missing what moves.
//!
//! When a posting is withdrawn while a board is being read, every later one
//! moves up a place, and the next page starts one too far: a job is skipped
//! without a trace, and a read taken for complete would close it. So each page
//! starts at the last posting of the page before. If anything else is there,
//! the list has moved, and the read is not complete.

/// Where the next page starts, and whether the list stood still.
#[derive(Default)]
pub(super) struct Position {
    offset: usize,
    /// The last posting read, when it had an id.
    last: Option<String>,
    started: bool,
    moved: bool,
}

impl Position {
    /// Where to start the next page.
    pub(super) fn offset(&self) -> usize {
        self.offset
    }

    /// True when no page showed that the list had moved.
    pub(super) fn held(&self) -> bool {
        !self.moved
    }

    /// Takes a page as it arrived and leaves only its new postings. Returns
    /// how many places of the list are behind us, or `None` at its end.
    ///
    /// Only a page without anything new proves the end. A short page does not,
    /// because a service could lower its page size.
    pub(super) fn take<T>(
        &mut self,
        page: &mut Vec<T>,
        id: impl Fn(&T) -> Option<String>,
    ) -> Option<usize> {
        let received = page.len();
        let last = page.last().and_then(&id);
        let repeated = usize::from(self.started);
        if self.started {
            let first = page.first().and_then(&id);
            if first.is_some() && first == self.last {
                page.remove(0);
            } else {
                self.moved = true;
            }
        }
        self.started = true;
        if received <= repeated {
            return None;
        }
        self.last = last;
        let behind = self.offset + received;
        self.offset = behind - 1;
        Some(behind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a list of letters in pages of three. Before each page but the
    /// first, `change` may alter the list. Returns what was read and whether
    /// the list held still.
    fn read(list: &str, change: impl Fn(usize, &mut Vec<char>)) -> (String, bool) {
        let mut list: Vec<char> = list.chars().collect();
        let (mut position, mut found) = (Position::default(), String::new());
        for number in 0..20 {
            change(number, &mut list);
            let mut page: Vec<char> = list
                .iter()
                .skip(position.offset())
                .take(3)
                .copied()
                .collect();
            let more = position.take(&mut page, |letter| Some(letter.to_string()));
            found.extend(page);
            if more.is_none() {
                return (found, position.held());
            }
        }
        panic!("never ended");
    }

    #[test]
    fn a_list_that_stands_still_is_read_once_and_whole() {
        for list in ["", "a", "ab", "abc", "abcd", "abcde", "abcdefghij"] {
            assert_eq!(read(list, |_, _| {}), (list.to_owned(), true));
        }
    }

    #[test]
    fn a_list_that_moves_is_noticed() {
        // "b" is withdrawn after the first page: "d" would have been skipped.
        let withdrawn =
            |number: usize, list: &mut Vec<char>| list.retain(|c| number != 1 || *c != 'b');
        assert_eq!(read("abcdef", withdrawn), ("abcdef".to_owned(), false));
        // A new posting at the top pushes the others down; nothing is skipped
        // below it, but the new one itself was not seen.
        let added = |number: usize, list: &mut Vec<char>| {
            if number == 1 {
                list.insert(0, 'z');
            }
        };
        assert!(!read("abcdef", added).1);
        // The posting at the seam goes, or everything does.
        assert!(
            !read("abcdef", |number, list| list
                .retain(|c| number != 1 || *c != 'c'))
            .1
        );
        assert!(
            !read("abcdef", |number, list| list.truncate(if number == 1 {
                0
            } else {
                6
            }))
            .1
        );
        // A withdrawal further down moves nothing that was read.
        assert_eq!(
            read("abcdef", |number, list| list
                .retain(|c| number != 1 || *c != 'e')),
            ("abcdf".to_owned(), true)
        );
    }

    #[test]
    fn a_posting_without_an_id_cannot_prove_anything() {
        let mut position = Position::default();
        let _ = position.take(&mut vec![1, 2], |_| None);
        let _ = position.take(&mut vec![2, 3], |_| None);
        assert!(!position.held());
    }
}
