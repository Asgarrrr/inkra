use std::collections::HashMap;
use std::ops::Range;

use gpui::{
    DecorationRun, HighlightStyle, Pixels, ShapedLine, SharedString, TextRun, TextStyle,
    UnderlineStyle, Window, px,
};
use inkra_markdown::{DisplayLine, Span, Styles};
use inkra_text::ByteOffset;

use super::line::FontRun;
use crate::decorations::Drawn;
use crate::theme::{self, ColorToken, Theme};

/// Resolves each `(Styles, composing, colour)` once per `shape_document` call: that
/// runs every frame, and a `TextStyle` clone per run would be per-frame waste.
pub(super) struct RunStyles<'a> {
    base: &'a TextStyle,
    theme: &'a Theme,
    decorations: Drawn<'a>,
    resolved: HashMap<RunKey, TextStyle>,
}

type RunKey = (Styles, bool, Option<ColorToken>);

impl<'a> RunStyles<'a> {
    pub(super) fn new(base: &'a TextStyle, theme: &'a Theme, decorations: &Drawn<'a>) -> Self {
        Self {
            base,
            theme,
            decorations: *decorations,
            resolved: HashMap::new(),
        }
    }

    /// What a run's style depends on. Revealed syntax and marked text win over every layer
    /// (decoration layer spec, D7).
    fn key(styles: Styles, composing: bool, color: Option<ColorToken>) -> RunKey {
        let color = color.filter(|_| !composing && !styles.contains(Styles::MARKER));
        (styles, composing, color)
    }

    fn run(&mut self, key: RunKey, len: usize) -> TextRun {
        let (base, theme) = (self.base, self.theme);
        self.resolved
            .entry(key)
            .or_insert_with(|| {
                let (styles, composing, color) = key;
                let mut style = theme::markdown_style(base, styles, theme);
                if let Some(token) = color {
                    style.color = theme.colors.color(token).into();
                }
                if composing { underlined(style) } else { style }
            })
            .to_run(len)
    }
}

fn underlined(style: TextStyle) -> TextStyle {
    let color = style.color;
    style.highlight(HighlightStyle {
        underline: Some(UnderlineStyle {
            color: Some(color),
            thickness: px(1.0),
            wavy: false,
        }),
        ..HighlightStyle::default()
    })
}

/// Runs indexed from zero within the line's shown text; `display` is over the line's own offsets.
/// Every range is clamped to the line, so a stale span mis-colours one frame instead of breaking
/// the run lengths. No two neighbours share a style, so the runs depend on the line's styles alone,
/// not on where marks happen to split.
pub(super) fn line_runs(
    line: &Range<ByteOffset>,
    spans: &[Span],
    marked: Option<&Range<ByteOffset>>,
    display: &DisplayLine,
    styles: &mut RunStyles<'_>,
) -> Vec<TextRun> {
    let clamp = |offset: ByteOffset| offset.clamp(line.start, line.end);

    let mut cuts = vec![line.start, line.end];
    for span in spans {
        cuts.extend([clamp(span.range.start), clamp(span.range.end)]);
    }
    if let Some(marked) = marked {
        cuts.extend([clamp(marked.start), clamp(marked.end)]);
    }
    for hidden in display.hidden() {
        cuts.extend([
            line.start + hidden.start.get(),
            line.start + hidden.end.get(),
        ]);
    }
    let decorations = styles.decorations.colors_in(line.clone());
    for (range, _) in &decorations {
        cuts.extend([range.start, range.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();

    // Each segment's colour, by its start's index in `cuts`; a later rank paints over. It stops at
    // the last coloured segment, so an undecorated line allocates none.
    let mut colors = Vec::new();
    for (range, token) in decorations {
        let first = cuts.partition_point(|&cut| cut < range.start);
        let last = cuts.partition_point(|&cut| cut < range.end);
        colors.resize(colors.len().max(last), None);
        colors[first..last].fill(Some(token));
    }

    let mut shown =
        display.to_display_sorted(cuts.iter().map(|&cut| ByteOffset::new(cut - line.start)));
    let mut from = shown.next().unwrap_or_default();
    let mut spans = spans.iter().peekable();
    let mut runs: Vec<TextRun> = Vec::with_capacity(cuts.len());
    let mut last = None;
    // `shown` is one ahead of `cuts`: each segment pairs its start with its end's display offset.
    for (ix, (&start, to)) in cuts.iter().zip(shown).enumerate() {
        let len = to.get() - from.get();
        from = to;
        if len == 0 {
            continue;
        }
        let color = colors.get(ix).copied().flatten();
        while spans.next_if(|span| span.range.end <= start).is_some() {}
        let span_styles = spans
            .peek()
            .filter(|span| span.range.start <= start)
            .map_or(Styles::NONE, |span| span.styles);
        let composing = marked.is_some_and(|marked| marked.start <= start && start < marked.end);
        let key = RunStyles::key(span_styles, composing, color);
        match runs.last_mut() {
            Some(run) if last == Some(key) => run.len += len,
            _ => runs.push(styles.run(key, len)),
        }
        last = Some(key);
    }
    if runs.is_empty() {
        runs.push(styles.run(RunStyles::key(Styles::NONE, false, None), 0));
    }
    runs
}

/// `runs` taken apart: the font runs shaping reads, and the paint runs over the glyphs, each with
/// equal neighbours merged, so a colour boundary cuts no font run (incremental layout spec, D13).
pub(super) fn apart(runs: Vec<TextRun>) -> (Vec<FontRun>, Box<[DecorationRun]>) {
    let mut fonts: Vec<FontRun> = Vec::with_capacity(runs.len());
    let mut paint: Vec<DecorationRun> = Vec::with_capacity(runs.len());
    for run in runs {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a line is far shorter than 4 GiB"
        )]
        let next = DecorationRun {
            len: run.len as u32,
            color: run.color,
            background_color: run.background_color,
            underline: run.underline,
            strikethrough: run.strikethrough,
        };
        match paint.last_mut() {
            Some(last) if same_paint(last, &next) => last.len += next.len,
            _ => paint.push(next),
        }
        match fonts.last_mut() {
            Some(last) if last.font == run.font => last.len += run.len,
            _ => fonts.push(FontRun {
                len: run.len,
                font: run.font,
            }),
        }
    }
    (fonts, paint.into_boxed_slice())
}

/// Whether two paint runs paint alike, whatever their lengths.
pub(super) fn same_paint(a: &DecorationRun, b: &DecorationRun) -> bool {
    a.color == b.color
        && a.background_color == b.background_color
        && a.underline == b.underline
        && a.strikethrough == b.strikethrough
}

/// What a prefix shapes.
#[derive(Clone, Copy)]
pub(super) enum Shape<'s> {
    /// A range of the line, `source` being its bytes, through `line_runs` like the body, so its
    /// weight, dim and IME underline match.
    Source {
        range: &'s Range<ByteOffset>,
        source: &'s str,
        size: Pixels,
    },
    /// A `•`, a number or a width key's widest number, styled `MARKER` alone: `MARKER` colours a
    /// run whatever else it carries, so the text alone keys the shape (task boxes spec, D3).
    Mark { text: &'s str, size: Pixels },
}

pub(super) fn show(
    shape: Shape<'_>,
    spans: &[Span],
    marked: Option<&Range<ByteOffset>>,
    styles: &mut RunStyles<'_>,
    window: &mut Window,
) -> ShapedLine {
    let (text, size, runs) = match shape {
        Shape::Source {
            range,
            source,
            size,
        } => {
            let len = range.end - range.start;
            let display = DisplayLine::new(ByteOffset::default()..ByteOffset::new(len), []);
            (
                source,
                size,
                line_runs(range, spans, marked, &display, styles),
            )
        }
        Shape::Mark { text, size } => {
            let key = RunStyles::key(Styles::MARKER, false, None);
            (text, size, vec![styles.run(key, text.len())])
        }
    };
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), size, &runs, None)
}

#[cfg(test)]
mod tests;
