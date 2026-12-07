//! The syntax layer's open function (code highlighting spec, D8).

use std::time::Instant;

use inkra_highlight::open_chunks;
use inkra_markdown::ParsedText;

use super::styled;
use crate::decorations::Chunk;

pub(super) fn open(parsed: &ParsedText, deadline: Instant) -> Vec<Chunk> {
    let chunks = open_chunks(parsed, || Instant::now() < deadline);
    chunks.into_iter().map(styled).collect()
}
