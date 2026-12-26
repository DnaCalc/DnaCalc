//! A text whose parts look different from one another (`WorkbookCell::pieces`).

use crate::css_text::CssText;
use calc_skin::{CellFace, TextPiece, TextScript, UnderlineStyle};
use leptos::prelude::*;

/// The pieces of a text in the cell's place, each with its whole look: the cell itself states none of it.
/// `unread` leaves the letters out of the page's text, which has them somewhere else.
pub(crate) fn view(pieces: &[TextPiece], normal: Option<&CellFace>, scale: f64, filled: bool, unread: bool) -> AnyView {
    pieces.iter().map(|piece| {
        let style = style(piece, normal, scale, filled);
        if unread {
            view! { <span style=style data-text=piece.text.clone()></span> }.into_any()
        } else {
            view! { <span style=style>{piece.text.clone()}</span> }.into_any()
        }
    }).collect_view().into_any()
}

/// The pieces as one text that breaks into lines: wrapped text stands in a flex box, where each would be a line of its own.
pub(crate) fn flowing(pieces: AnyView) -> AnyView {
    view! { <span>{pieces}</span> }.into_any()
}

fn style(piece: &TextPiece, normal: Option<&CellFace>, scale: f64, filled: bool) -> CssText {
    let effects = piece.effects;
    let underline = effects.underline.filter(|line| *line != UnderlineStyle::None);
    let lines = [underline.map(|_| "underline"), effects.strikethrough.then_some("line-through")]
        .into_iter().flatten().collect::<Vec<_>>().join(" ");
    let double = matches!(underline, Some(UnderlineStyle::Double | UnderlineStyle::DoubleAccounting));
    let script = piece.script.is_some();
    CssText::of([
        ("font-weight", effects.bold.then(|| "bold".into())),
        ("font-style", effects.italic.then(|| "italic".into())),
        ("text-decoration-line", (!lines.is_empty()).then_some(lines)),
        ("text-decoration-style", double.then(|| "double".into())),
        // Automatic is the view's ink, whatever the cell's own font has.
        ("color", crate::ink::css(piece.color, filled).or_else(|| Some("var(--dna-ink)".into()))),
        ("vertical-align", piece.script.map(|script| match script {
            TextScript::Superscript => "super".into(),
            TextScript::Subscript => "sub".into(),
        })),
        ("line-height", script.then(|| "0".into())),
    ]).and(piece.face.as_deref().or(normal).map(|face| format!(
        "{};font-family:var(--dna-cell-family);font-size:{};font-size-adjust:var(--dna-cell-adjust);",
        face.css(scale, None),
        if script { "calc(var(--dna-cell-size)*2/3)" } else { "var(--dna-cell-size)" })))
}
