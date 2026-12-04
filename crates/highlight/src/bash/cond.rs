//! Bash's conditional `[[ … ]]` and the regex after its `=~` (code highlighting spec, S3
//! deviation 5).

use crate::TokenClass::{Operator, Punctuation, String};
use crate::scan::skip_spaces;
use crate::state::{Nest, Prev};

use super::{Tokens, is_separator};

/// Whether a regex's word ends at `at`, outside its parens: at a blank, `;`, `&`, `)`, a `<` or
/// `>` that opens no process substitution, or the line end.
fn ends_regex(bytes: &[u8], at: usize) -> bool {
    match bytes.get(at) {
        None => true,
        Some(b'<' | b'>') => bytes.get(at + 1) != Some(&b'('),
        Some(&byte) => byte.is_ascii_whitespace() || b";&)".contains(&byte),
    }
}

/// Whether the `(` at `at` opens a process substitution, `<(` or `>(`.
pub(super) fn opens_substitution(bytes: &[u8], at: usize) -> bool {
    at.checked_sub(1)
        .is_some_and(|before| matches!(bytes[before], b'<' | b'>'))
}

impl Tokens<'_> {
    /// Past a conditional's `=~` that ends at `end`: opens the regex at the next word, unless that
    /// word is `]]`. Where lexing goes on.
    pub(super) fn open_regex(&mut self, end: usize) -> usize {
        let bytes = self.line.as_bytes();
        let start = skip_spaces(bytes, end);
        // bash reads a word `]]` alone as the closer, even where the regex would stand.
        if !(bytes[start..].starts_with(b"]]") && ends_regex(bytes, start + 2)) {
            self.state.push(Nest::Regex);
        }
        start
    }

    /// Lexes what starts at `at` inside a regex: its end, or `None` when no regex is open or its
    /// word ends at `at`, its entry then popped.
    pub(super) fn regex(&mut self, at: usize) -> Option<usize> {
        let in_paren = match self.state.top() {
            Some(Nest::Regex) => false,
            Some(Nest::RegexParen) => true,
            _ => return None,
        };
        let bytes = self.line.as_bytes();
        if !in_paren && ends_regex(bytes, at) {
            self.state.pop();
            return None;
        }
        let class = match bytes[at] {
            b'<' | b'>' if bytes.get(at + 1) == Some(&b'(') => Operator,
            b'(' if opens_substitution(bytes, at) => {
                self.state.push(Nest::Paren);
                self.state.prev = Prev::Other;
                Punctuation
            }
            b'(' => {
                self.state.push(Nest::RegexParen);
                String
            }
            b')' => {
                self.state.pop();
                String
            }
            byte if byte.is_ascii_whitespace() => return Some(at + 1),
            byte if is_separator(byte) => String,
            _ => return Some(self.segments(at, Some(String))),
        };
        self.sink.push(at..at + 1, class);
        Some(at + 1)
    }
}

#[cfg(test)]
mod tests;
