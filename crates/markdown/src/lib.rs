mod changed;
mod cmark;
mod content_lines;
mod cycle;
mod display;
mod front_matter;
mod gutters;
mod items;
mod links;
mod list_edit;
mod markup;
mod parse;
mod reveal;
mod spans;
mod splice;
mod structure;
mod styles;
#[cfg(test)]
mod testing;

pub use changed::changed;
pub use content_lines::content_lines;
pub use cycle::cycle_tasks;
pub use display::{DisplayLine, DisplayOffset};
pub use front_matter::front_matter;
pub use items::gutter::{Gutter, ItemMarker, ItemPart, Task, WidthKey};
pub use links::{Link, LinkKind, link_at, links};
pub use list_edit::{
    ItemEdit, ListEdit, continue_list, indent_items, outdent_items, remove_markup,
};
pub use markup::markup;
pub use parse::{CodeBlock, Heading, Markdown, ParsedText, Span, parse};
pub use pulldown_cmark::HeadingLevel;
pub use reveal::{Conceal, Conceals, is_active};
pub(crate) use structure::{Item, Leaf, LeafKind, Structure};
pub use styles::{HEADING_LEVELS, Styles};
