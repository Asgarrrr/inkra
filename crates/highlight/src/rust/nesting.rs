//! Rust punctuation, operators and attribute openers, and the nesting stack they push and pop:
//! brackets, generic lists and attributes (code highlighting spec, D2 and D4).

use crate::TokenClass::{self, Attribute, Operator, Punctuation};
use crate::state::{Nest, Prev};

use super::Tokens;

/// Bytes an operator run is made of; `<`, `>` and `.` lex apart.
const OPERATORS: &[u8] = b"+-*/%^!&|=?~@";

impl Tokens<'_> {
    /// The symbol at `at`, a byte that starts no comment, literal, word or whitespace: its end.
    pub(super) fn symbol(&mut self, at: usize) -> usize {
        let rest = &self.line.as_bytes()[at..];
        let (len, class) = if rest.starts_with(b"->") || rest.starts_with(b"=>") {
            (2, Some(Operator))
        } else if rest.starts_with(b"::") {
            (2, Some(Punctuation))
        } else {
            match rest[0] {
                b'.' => (
                    rest.iter().take_while(|&&byte| byte == b'.').count(),
                    Some(Operator),
                ),
                b'#' => self.hash(rest),
                b'(' => self.open(Nest::Paren),
                b'[' => self.open(Nest::Bracket),
                b'{' => {
                    self.drop_generics();
                    self.open(Nest::Brace)
                }
                b')' => (1, Some(self.close(&[Nest::Paren]))),
                b']' => (1, Some(self.close(&[Nest::Bracket, Nest::Attribute]))),
                b'}' => (1, Some(self.close(&[Nest::Brace]))),
                b'>' => (1, Some(self.close_generic())),
                b';' => {
                    self.drop_generics();
                    (1, Some(Punctuation))
                }
                b',' | b':' => (1, Some(Punctuation)),
                b'<' if self.state.room()
                    && matches!(
                        self.state.prev,
                        Prev::Type | Prev::TypeKeyword | Prev::FnName | Prev::PathSep
                    ) =>
                {
                    self.open(Nest::Generic)
                }
                b'<' => (1, Some(Operator)),
                byte if OPERATORS.contains(&byte) => (operator_len(rest), Some(Operator)),
                _ => (1, None),
            }
        };
        let class = if self.state.attribute.is_some() {
            Some(Attribute)
        } else {
            class
        };
        if let Some(class) = class {
            self.push(at..at + len, class);
        }
        self.state.prev = match &rest[..len] {
            b"::" => Prev::PathSep,
            b"." => Prev::Dot,
            _ => Prev::Other,
        };
        at + len
    }

    /// `#[` or `#![` opens an attribute, outside one and with room on the stack; else `#` alone.
    fn hash(&mut self, rest: &[u8]) -> (usize, Option<TokenClass>) {
        let bang = usize::from(rest.get(1) == Some(&b'!'));
        if rest.get(1 + bang) == Some(&b'[') && self.state.attribute.is_none() && self.state.room()
        {
            self.state.push(Nest::Attribute);
            self.state.attribute = Some(self.state.depth);
            (2 + bang, Some(Attribute))
        } else {
            (1, None)
        }
    }

    fn open(&mut self, nest: Nest) -> (usize, Option<TokenClass>) {
        self.state.push(nest);
        (1, Some(Punctuation))
    }

    /// Drops the open generic lists, so a `<` taken for one does not outlive its bracket, then pops
    /// down through the innermost entry in `closes` (D7 of the highlight segments spec); past
    /// depth 16, where the top is unknown, one entry.
    fn close(&mut self, closes: &[Nest]) -> TokenClass {
        self.drop_generics();
        if self.state.top().is_none() {
            self.state.pop();
            return Punctuation;
        }
        let matched = self.state.pop_to(|nest| closes.contains(&nest));
        if self
            .state
            .attribute
            .is_some_and(|depth| depth > self.state.depth)
        {
            self.state.attribute = None;
        }
        if matched == Some(Nest::Attribute) {
            Attribute
        } else {
            Punctuation
        }
    }

    /// A `>` pops a generic list on top; else it is a comparison.
    fn close_generic(&mut self) -> TokenClass {
        if self.state.top() == Some(Nest::Generic) {
            self.state.pop();
            Punctuation
        } else {
            Operator
        }
    }

    fn drop_generics(&mut self) {
        while self.state.top() == Some(Nest::Generic) {
            self.state.pop();
        }
    }
}

/// The operator run at the start of `rest`, up to a comment's start.
fn operator_len(rest: &[u8]) -> usize {
    (0..rest.len())
        .find(|&at| !OPERATORS.contains(&rest[at]) || matches!(rest[at..], [b'/', b'/' | b'*', ..]))
        .unwrap_or(rest.len())
}

#[cfg(test)]
mod tests;
