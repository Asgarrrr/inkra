//! `↩` on a held line, a code line or a quote line: the split, rules 2, 3 and 8 (list editing
//! spec, D2).

use super::tests::check;

#[test]
fn a_held_line_goes_on_in_its_item() {
    check(&[
        ("- a\n  b|", "- a\n  b\n  |"),
        ("- a\n  b |c", "- a\n  b\n  |c"),
        ("- a\n  b|\n  c", "- a\n  b\n  |\n  c"),
        ("- a\n  - b\n    c|", "- a\n  - b\n    c\n    |"),
        ("- a\n  - b\n\n  c|", "- a\n  - b\n\n  c\n  |"),
        ("-   a\n    b|", "-   a\n    b\n    |"),
        ("- a\nb|", "- a\nb\n  |"),
        ("> - a\nb|", "> - a\nb\n>   |"),
        ("- [ ] a\n  b|", "- [ ] a\n  b\n  |"),
    ]);
    // A lazy line below a blank new line takes the container prefix, so it stays in the item.
    check(&[
        ("- a\n  b|\nz", "- a\n  b\n  |\n  z"),
        ("- a\nb|\nz", "- a\nb\n  |\n  z"),
        ("1. a\n   9. a|\nz", "1. a\n   9. a\n   |\n   z"),
        ("> - a\n>   b|\nz", "> - a\n>   b\n>   |\n>   z"),
        ("- a\n  b|c\nz", "- a\n  b\n  |c\nz"),
        ("- a\n  b|\n- c", "- a\n  b\n  |\n- c"),
    ]);
}

/// The line the caret leaves turns blank, so it keeps its quote part alone, trimmed.
#[test]
fn at_a_held_lines_text_start_the_line_left_keeps_its_quote_part() {
    check(&[
        ("- a\n  |b", "- a\n\n  |b"),
        ("> - a\n>   |b", "> - a\n>\n>   |b"),
        ("> > - a\n> >   |b", "> > - a\n> >\n> >   |b"),
        ("> - a\n|b", "> - a\n>\n>   |b"),
        ("- a\n|b", "- a\n\n  |b"),
    ]);
}

#[test]
fn a_code_line_goes_on_in_its_block() {
    check(&[
        ("- [ ] a\n  ```\n  x|", "- [ ] a\n  ```\n  x\n  |"),
        ("- a\n\n      x|", "- a\n\n      x\n      |"),
        ("- a\n  ```\n|\n  x", "- a\n  ```\n\n  |\n  x"),
        ("> ```\n> x|", "> ```\n> x\n> |"),
        ("> ```\n> x\n> |", "> ```\n> x\n>\n> |"),
        ("> - a\n>   ```\n>   x|", "> - a\n>   ```\n>   x\n>   |"),
    ]);
}

#[test]
fn a_fence_on_a_marker_line_opens_a_code_line_in_its_item() {
    check(&[
        ("- ```rust|", "- ```rust\n  |"),
        ("> - ```|", "> - ```\n>   |"),
        ("10. ```|", "10. ```\n    |"),
    ]);
}

#[test]
fn a_quote_line_continues_its_quote() {
    check(&[
        ("> a|", "> a\n> |"),
        ("> > a|", "> > a\n> > |"),
        ("> a |b", "> a\n> |b"),
        ("> |a", ">\n> |a"),
        (">a|", ">a\n> |"),
        ("  > a|", "  > a\n  > |"),
        ("> a\nb|", "> a\nb\n> |"),
        ("> > a\nb|", "> > a\nb\n> > |"),
        // A lazy line shows no `>`; the line left takes the quote's.
        ("> a\n|b", "> a\n>\n> |b"),
        ("> > a\n|b", "> > a\n> >\n> > |b"),
    ]);
    // A lazy line below a blank new line takes the quote's `>`, so it stays in the quote.
    check(&[
        ("> a|\nz", "> a\n> |\n> z"),
        ("> a\nb|\nz", "> a\nb\n> |\n> z"),
    ]);
}

/// Rule 3 reads an indented code block on a marker line as it reads a fence: accepted, rare.
#[test]
fn indented_code_on_a_marker_line_opens_a_line_at_the_item_text() {
    check(&[("-     code|", "-     code\n  |")]);
}
