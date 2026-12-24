//! The commands that paste one part of the copied cells.

use calc_skin::{PasteContents, PastePart};

/// What a command pastes. `None` for a command that pastes otherwise.
pub fn pasted(command: &str) -> Option<PasteContents> {
    Some(match command {
        "classic.paste-all" => special(PastePart::All),
        "classic.paste-values" => PasteContents::Values,
        "classic.paste-formulas" => PasteContents::Formulas,
        "classic.paste-transpose" => PasteContents::AllTransposed,
        "classic.paste-formatting" => special(PastePart::Formats),
        "classic.paste-values-number-formats" => special(PastePart::ValuesAndNumberFormats),
        "classic.paste-formulas-number-formats" => special(PastePart::FormulasAndNumberFormats),
        "classic.paste-no-borders" => special(PastePart::AllExceptBorders),
        "classic.paste-link" => PasteContents::Link,
        _ => return None,
    })
}

/// One part of the copied cells as it is: not turned, blanks included, no arithmetic.
pub const fn special(part: PastePart) -> PasteContents {
    PasteContents::Special { part, transpose: false, skip_blanks: false, arithmetic: None }
}
