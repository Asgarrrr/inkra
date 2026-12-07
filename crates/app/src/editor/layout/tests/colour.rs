//! Colour is painted over a line's glyphs, never shaped into them (incremental layout spec, D13).

use gpui::{AppContext, Entity, Pixels, TestAppContext, Window, px};
use inkra_markdown::DisplayLine;
use inkra_text::{Buffer, ByteOffset};

use super::super::DocumentLayout;
use super::Inputs;

fn layout_of(
    inputs: &Inputs,
    text: &str,
    window: &mut Window,
    cx: &mut gpui::App,
) -> DocumentLayout {
    let buffer: Entity<Buffer> = cx.new(|_| Buffer::new(text));
    inputs.layout(&buffer, None, window, cx)
}

/// Equal but for the rounding of one subtraction.
fn close(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(0.01)
}

#[gpui::test]
fn a_colour_boundary_cuts_no_font_run(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let text = "see [x](y) here";
        let layout = layout_of(&Inputs::at_end(text, None), text, window, cx);
        let line = &layout.lines[0].line;
        assert_eq!(line.shape.text.as_ref(), "see x here");
        assert_eq!(
            line.shape.fonts.len(),
            1,
            "one font, though the link is coloured"
        );
        assert_eq!(line.paint_runs.len(), 3);
    });
}

#[gpui::test]
fn a_font_boundary_cuts_no_paint_run(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let text = "a **b** c\nend";
        let layout = layout_of(&Inputs::at_end(text, None), text, window, cx);
        let line = &layout.lines[0].line;
        assert_eq!(line.shape.text.as_ref(), "a b c");
        assert_eq!(line.shape.fonts.len(), 3, "bold between two plain runs");
        let lens: Vec<_> = line.paint_runs.iter().map(|run| run.len).collect();
        assert_eq!(lens, [5], "one colour, though the font changes");
    });
}

/// The composition underline is paint: the marked text keeps its colour and gains the underline.
#[gpui::test]
fn a_composition_underlines_only_its_paint_run(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let text = "see here now\nend";
        let inputs = Inputs {
            marked: Some(ByteOffset::new(4)..ByteOffset::new(8)),
            ..Inputs::at_end(text, None)
        };
        let layout = layout_of(&inputs, text, window, cx);
        let runs = &layout.lines[0].line.paint_runs;
        let underlined: Vec<_> = runs
            .iter()
            .map(|run| (run.len, run.underline.is_some()))
            .collect();
        assert_eq!(underlined, [(4, false), (4, true), (4, false)]);
        assert!(runs.iter().all(|run| run.color == runs[0].color));
    });
}

/// The row a glyph paints on is the one `rows` puts its byte on, at the same `x`.
#[gpui::test]
fn each_painted_row_holds_its_rows_glyphs(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    cx.update(|window, cx| {
        let text = format!(
            "{}**bold words here** {}",
            "word ".repeat(12),
            "word ".repeat(30)
        );
        let layout = layout_of(&Inputs::at_end(&text, Some(160.)), &text, window, cx);
        let line = &layout.lines[0].line;
        let shape = &line.shape;
        let painted = shape.row_layouts();
        assert!(line.rows.len() > 2, "{} rows", line.rows.len());
        assert_eq!(painted.len(), line.rows.len());

        let display: &DisplayLine = &line.display;
        let unwrapped = &shape.wrapped.unwrapped_layout;
        let glyphs = |layout: &gpui::LineLayout| {
            let runs = layout.runs.iter();
            runs.flat_map(|run| {
                run.glyphs
                    .iter()
                    .map(move |glyph| (run.font_id, glyph.clone()))
            })
            .collect::<Vec<_>>()
        };
        let all = glyphs(unwrapped);
        let mut next = 0;
        for (k, (row, cut)) in line.rows.iter().zip(painted).enumerate() {
            let start = display.to_display(ByteOffset::new(row.start)).get();
            let end = line.rows.get(k + 1).map_or(unwrapped.len, |next| {
                display.to_display(ByteOffset::new(next.start)).get()
            });
            for (font, glyph) in glyphs(cut) {
                let (original_font, original) = &all[next];
                next += 1;
                assert_eq!(
                    (font, glyph.id, glyph.index),
                    (*original_font, original.id, original.index)
                );
                assert!(
                    (start..end).contains(&glyph.index),
                    "row {k}: byte {}",
                    glyph.index
                );
                let x = glyph.position.x + row.start_x;
                assert!(close(x, original.position.x), "row {k}: {x:?}");
            }
        }
        assert_eq!(next, all.len(), "every glyph paints once");
        let width = painted
            .iter()
            .map(|row| row.width)
            .fold(px(0.), |sum, width| sum + width);
        assert!(close(width, unwrapped.width), "{width:?}");
    });
}
