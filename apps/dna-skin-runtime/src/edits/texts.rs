//! What commands of the Home tab do to the text of the selected objects.

use super::{NO_COLOR, formats, next_format};
use calc_skin::grid::Key;
use calc_skin::{
    CellFormatFacts, CellFormatting, DrawingEdit, FormatColor, HorizontalAlignment, RawValue, TextLook, UnderlineStyle,
};
use serde_json::Value;

pub const NO_TEXT: &str = "Choose something with text first, such as a title.";

/// The look of a text as the format of a cell, which the commands of the Home tab step from and show. `active_format`
/// is what a text whose parts differ steps from.
pub fn as_format(look: &TextLook) -> CellFormatFacts {
    let line = |on: bool| if on { UnderlineStyle::Single } else { UnderlineStyle::None };
    let common = CellFormatting {
        font_name: look.face.clone(),
        font_size: look.size.clone(),
        bold: look.bold,
        italic: look.italic,
        underline: look.underline.map(line),
        horizontal: look.across,
        vertical: look.down,
        ..Default::default()
    };
    let one = CellFormatting {
        bold: Some(look.bold.unwrap_or(false)),
        italic: Some(look.italic.unwrap_or(false)),
        underline: Some(look.underline.map_or(UnderlineStyle::None, line)),
        ..common.clone()
    };
    CellFormatFacts {
        common,
        active: Key(0, 0, 1, 1),
        sample: RawValue::Blank,
        sample_text: String::new(),
        custom_formats: Vec::new(),
        normal_font: (String::new(), String::new()),
        date1904: false,
        merge_discards: false,
        merge_across_discards: false,
        active_format: Some(Box::new(one)),
    }
}

/// What a command does to the selected objects, whose text looks like `now`. None for a command that is for cells only,
/// and nothing to do where the text is as wanted.
pub fn on_objects(command: &str, args: &Value, now: Option<&TextLook>) -> Option<Result<Option<DrawingEdit>, String>> {
    let format = match command {
        "grid.fill-color" => {
            return Some(formats::color(args).map(|color| Some(DrawingEdit::Fill((color != FormatColor::Automatic).then_some(color)))));
        }
        "grid.font-name" => formats::font_name(args),
        "grid.font-size" => formats::font_size(args),
        "grid.font-color" => formats::color(args).map(|color| CellFormatting { font_color: Some(color), ..Default::default() }),
        "grid.bold" | "grid.italic" | "grid.underline" | "grid.increase-font-size" | "grid.decrease-font-size" | "grid.align-left"
        | "grid.align-center" | "grid.align-right" | "grid.align-top" | "grid.align-middle" | "grid.align-bottom" => {
            let step = formats::step(command)?;
            match now {
                None => Err(NO_TEXT.to_owned()),
                Some(now) => next_format(step, &as_format(now)).ok_or_else(|| "Choose a font size: the texts have different ones.".into()),
            }
        }
        _ => return None,
    };
    Some(format.map(|format| {
        let look = TextLook {
            face: format.font_name,
            size: format.font_size,
            bold: format.bold,
            italic: format.italic,
            underline: format.underline.map(|line| line != UnderlineStyle::None),
            color: format.font_color,
            // Text in an object stands at one side: the button it has already gives it the left one.
            across: format.horizontal.map(|across| if across == HorizontalAlignment::General { HorizontalAlignment::Left } else { across }),
            down: format.vertical,
        };
        (look != TextLook::default()).then_some(DrawingEdit::Font(look))
    }))
}

/// What the texts have in common.
pub fn in_common(looks: impl IntoIterator<Item = TextLook>) -> Option<TextLook> {
    fn same<T: PartialEq>(a: Option<T>, b: Option<T>) -> Option<T> {
        a.filter(|a| b.as_ref() == Some(a))
    }
    looks.into_iter().reduce(|a, b| TextLook {
        face: same(a.face, b.face),
        size: same(a.size, b.size),
        bold: same(a.bold, b.bold),
        italic: same(a.italic, b.italic),
        underline: same(a.underline, b.underline),
        color: same(a.color, b.color),
        across: same(a.across, b.across),
        down: same(a.down, b.down),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::VerticalAlignment;
    use serde_json::json;

    fn made(command: &str, args: Value, now: &TextLook) -> TextLook {
        match on_objects(command, &args, Some(now)).unwrap().unwrap() {
            Some(DrawingEdit::Font(look)) => look,
            other => panic!("{command}: {other:?}"),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_home_tab_changes_the_text_of_objects() {
        let title = TextLook { face: Some("Arial".into()), size: Some("14".into()), bold: Some(false), italic: Some(false), underline: Some(false), ..Default::default() };
        let nothing = TextLook::default;
        assert_eq!(made("grid.bold", Value::Null, &title), TextLook { bold: Some(true), ..nothing() });
        assert_eq!(made("grid.underline", Value::Null, &title), TextLook { underline: Some(true), ..nothing() });
        assert_eq!(made("grid.increase-font-size", Value::Null, &title), TextLook { size: Some("16".into()), ..nothing() });
        assert_eq!(made("grid.font-size", json!("10.5"), &title), TextLook { size: Some("10.5".into()), ..nothing() });
        assert_eq!(made("grid.font-name", json!("Verdana"), &title), TextLook { face: Some("Verdana".into()), ..nothing() });
        assert_eq!(made("grid.font-color", json!("#FF0000"), &title), TextLook { color: Some(FormatColor::Rgb([0xFF, 0, 0])), ..nothing() });
        assert_eq!(made("grid.align-middle", Value::Null, &title), TextLook { down: Some(VerticalAlignment::Center), ..nothing() });
        assert_eq!(on_objects("grid.fill-color", &json!("automatic"), None), Some(Ok(Some(DrawingEdit::Fill(None)))));
        assert!(on_objects("grid.fill-color", &json!("red"), None).unwrap().unwrap_err() == NO_COLOR);
        assert!(on_objects("grid.bold", &Value::Null, None).unwrap().is_err(), "a series has no text");
        assert!(on_objects("grid.merge-cells", &Value::Null, Some(&title)).is_none(), "for cells only");

        let label = TextLook { size: Some("9".into()), bold: Some(true), ..title.clone() };
        let both = in_common([title, label]).unwrap();
        assert_eq!((both.face.as_deref(), &both.size, both.bold), (Some("Arial"), &None, None));
        assert_eq!(made("grid.bold", Value::Null, &both), TextLook { bold: Some(true), ..nothing() });
        assert!(on_objects("grid.increase-font-size", &Value::Null, Some(&both)).unwrap().is_err());
    }
}
