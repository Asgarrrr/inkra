//! One parse per buffer version, shared by every view of that buffer (splits spec, S2), and the
//! seed a list command hands it (list editing spec, D10).

use std::collections::HashMap;
use std::collections::hash_map::Entry::{Occupied, Vacant};
use std::rc::Rc;

use gpui::{App, AppContext as _, BorrowAppContext, Entity, EntityId, Global, Subscription};
use inkra_markdown::{Markdown, ParsedText};
use inkra_text::{Buffer, Version};

#[derive(Default)]
pub(crate) struct Parses(HashMap<EntityId, Parse>);

impl Global for Parses {}

struct Parse {
    version: Version,
    markdown: Rc<Markdown>,
    seed: Option<Seed>,
    _released: Subscription,
}

/// The parse of the text a diff at `base` makes, `len` bytes long, for the first miss after it.
struct Seed {
    base: Version,
    markdown: Rc<Markdown>,
    len: usize,
}

#[cfg(test)]
thread_local! {
    static PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A miss parses once, unless a seed for the version left holds its parse; a parse drops at its
/// buffer's release.
pub(crate) fn parsed(buffer: &Entity<Buffer>, cx: &mut App) -> Rc<Markdown> {
    let (id, version) = (buffer.entity_id(), buffer.read(cx).version());
    let len = buffer.read(cx).text().len();
    if let Some(parse) = cx.default_global::<Parses>().0.get_mut(&id) {
        if parse.version == version {
            return Rc::clone(&parse.markdown);
        }
        if let Some(seed) = parse.seed.take().filter(|seed| seed.base == parse.version) {
            // The command read the text at `base`, and its diff landed whole (D10, the invariant).
            debug_assert_eq!(seed.len, len, "a seed for another text");
            parse.version = version;
            parse.markdown = seed.markdown;
            let markdown = Rc::clone(&parse.markdown);
            #[cfg(test)]
            assert_eq!(
                *markdown,
                inkra_markdown::parse(buffer.read(cx).text()),
                "a seed for another text"
            );
            return markdown;
        }
    }
    #[cfg(test)]
    PARSED.set(PARSED.get() + 1);
    let markdown = Rc::new(inkra_markdown::parse(buffer.read(cx).text()));
    keep(buffer, version, Rc::clone(&markdown), cx);
    markdown
}

/// The one place a note's buffer is built: born with its parse, its first version never misses.
pub(crate) fn buffer(parsed: ParsedText, cx: &mut App) -> Entity<Buffer> {
    let (text, markdown) = parsed.into_parts();
    let buffer = cx.new(|_| Buffer::new(text));
    let version = buffer.read(cx).version();
    keep(&buffer, version, Rc::new(markdown), cx);
    buffer
}

fn keep(buffer: &Entity<Buffer>, version: Version, markdown: Rc<Markdown>, cx: &mut App) {
    let id = buffer.entity_id();
    cx.default_global::<Parses>();
    cx.update_global(|parses: &mut Parses, cx| match parses.0.entry(id) {
        Occupied(mut known) => {
            let parse = known.get_mut();
            parse.version = version;
            parse.markdown = markdown;
        }
        Vacant(new) => {
            new.insert(Parse {
                version,
                markdown,
                seed: None,
                _released: cx.observe_release(buffer, move |_, cx| {
                    cx.global_mut::<Parses>().0.remove(&id);
                }),
            });
        }
    });
}

/// Keeps `parsed` as the parse of `buffer`'s current version, whose text it holds.
pub(crate) fn adopt(buffer: &Entity<Buffer>, parsed: ParsedText, cx: &mut App) {
    let (text, markdown) = parsed.into_parts();
    debug_assert_eq!(text, buffer.read(cx).text(), "a parse of another text");
    let version = buffer.read(cx).version();
    keep(buffer, version, Rc::new(markdown), cx);
}

/// Hands `markdown`, the parse of the text a diff at `base` makes, to the next miss; nothing when
/// the buffer's parse is not at `base`.
pub(crate) fn seed(
    buffer: &Entity<Buffer>,
    base: Version,
    (markdown, len): (Markdown, usize),
    cx: &mut App,
) {
    let parse = cx.default_global::<Parses>().0.get_mut(&buffer.entity_id());
    if let Some(parse) = parse.filter(|parse| parse.version == base) {
        parse.seed = Some(Seed {
            base,
            markdown: Rc::new(markdown),
            len,
        });
    }
}

/// Drops the seed no miss took: its diff did not land.
pub(crate) fn unseed(buffer: &Entity<Buffer>, cx: &mut App) {
    if let Some(parse) = cx.default_global::<Parses>().0.get_mut(&buffer.entity_id()) {
        parse.seed = None;
    }
}

#[cfg(test)]
pub(crate) fn cached(cx: &App) -> usize {
    cx.try_global::<Parses>().map_or(0, |parses| parses.0.len())
}

/// The misses that parsed so far on this thread.
#[cfg(test)]
pub(crate) fn parse_count() -> usize {
    PARSED.with(std::cell::Cell::get)
}

/// Whether a seed waits for `buffer`'s next miss.
#[cfg(test)]
pub(crate) fn seeded(buffer: &Entity<Buffer>, cx: &App) -> bool {
    cx.try_global::<Parses>()
        .and_then(|parses| parses.0.get(&buffer.entity_id()))
        .is_some_and(|parse| parse.seed.is_some())
}
