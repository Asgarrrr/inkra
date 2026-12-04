use unicode_segmentation::GraphemeCursor;

use crate::anchor::Bias;
use crate::offset::ByteOffset;

use super::Buffer;

/// The last grapheme start in `text` before `index`, or 0. Cost is local to `index`.
#[must_use]
pub fn previous_grapheme(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    let floor = text.floor_char_boundary(index);
    let mut cursor = GraphemeCursor::new(floor, text.len(), true);
    if floor < index && cursor.is_boundary(text, 0).unwrap_or(false) {
        return floor;
    }
    cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
}

/// `index` floored to a char of `text`, then onto the grapheme boundary before (`Left`) or
/// after (`Right`) it.
#[must_use]
pub fn clip_grapheme(text: &str, index: usize, bias: Bias) -> usize {
    let index = text.floor_char_boundary(index);
    let mut cursor = GraphemeCursor::new(index, text.len(), true);
    if cursor.is_boundary(text, 0).unwrap_or(true) {
        return index;
    }
    let snapped = match bias {
        Bias::Left => cursor.prev_boundary(text, 0).ok().flatten(),
        Bias::Right => cursor.next_boundary(text, 0).ok().flatten(),
    };
    snapped.unwrap_or(index)
}

impl Buffer {
    /// The last grapheme start before `offset`, or 0. Cost is local to `offset`.
    #[must_use]
    pub fn previous_grapheme(&self, offset: ByteOffset) -> ByteOffset {
        ByteOffset::new(previous_grapheme(&self.text, offset.get()))
    }

    /// The first grapheme start after `offset`, or the end. Cost is local to `offset`.
    #[must_use]
    pub fn next_grapheme(&self, offset: ByteOffset) -> ByteOffset {
        let len = self.text.len();
        if offset.get() >= len {
            return self.len();
        }
        let ceil = (offset.get()..=len)
            .find(|&i| self.text.is_char_boundary(i))
            .unwrap_or(len);
        let mut cursor = GraphemeCursor::new(ceil, len, true);
        if ceil > offset.get() && cursor.is_boundary(&self.text, 0).unwrap_or(false) {
            return ByteOffset::new(ceil);
        }
        ByteOffset::new(
            cursor
                .next_boundary(&self.text, 0)
                .ok()
                .flatten()
                .unwrap_or(len),
        )
    }

    #[must_use]
    pub fn clip(&self, offset: ByteOffset) -> ByteOffset {
        let mut index = offset.get().min(self.text.len());
        while !self.text.is_char_boundary(index) {
            index -= 1;
        }
        ByteOffset::new(index)
    }

    /// `clip`, then onto the grapheme boundary before (`Left`) or after (`Right`) it.
    #[must_use]
    pub fn clip_grapheme(&self, offset: ByteOffset, bias: Bias) -> ByteOffset {
        ByteOffset::new(clip_grapheme(&self.text, offset.get(), bias))
    }
}
