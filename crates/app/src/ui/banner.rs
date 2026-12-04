//! A full-width status line over a group's note: the gone banner and the notice.

use gpui::{App, Div, Styled, div};

use super::{Color, UiText};
use crate::theme;

/// What a banner reports; it picks the text and background colours together.
#[derive(Clone, Copy)]
pub(crate) enum Severity {
    Warning,
    Error,
}

/// The line's look; the caller adds its selector, content and layout.
pub(crate) fn banner(severity: Severity, cx: &App) -> Div {
    let theme = theme::current(cx);
    let (text, background) = match severity {
        Severity::Warning => (Color::Warning, theme.colors.warning_background),
        Severity::Error => (Color::Error, theme.colors.error_background),
    };
    div()
        .flex_none()
        .px_4()
        .bg(background)
        .ui_text()
        .text_color(text.rgba(theme))
}
