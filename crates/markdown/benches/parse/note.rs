//! The note the `parse` and `list_edit` benches build, so their figures compare.

const SECTION: &str = "## A section heading\n\
\n\
Plain prose with **strong**, *emphasis*, ~~struck~~ and `code`, then a\n\
[link](https://example.com/path), a [[Wiki Page|wikilink]] and a [[Bare Link]].\n\
A second line of the same paragraph, long enough to wrap once at seventy columns.\n\
\n\
> A quote with *emphasis* that runs onto\n\
> a second line.\n\
\n\
- a bullet with **bold**\n\
- [ ] a task\n\
  - a nested bullet\n\
1. a numbered item\n\
\n\
```rust\n\
let x = 1;\n\
```\n\
\n";

pub(crate) fn build_note(bytes: usize) -> String {
    let mut text = String::from("---\ntitle: Bench\n---\n# Title\n\n");
    while text.len() < bytes {
        text.push_str(SECTION);
    }
    text
}
