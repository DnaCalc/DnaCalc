//! Fill Effects: two colors that run into each other, for cells in Format Cells and for shapes and the parts of a chart in
//! a dialog of their own.

use super::colors;
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target, Value};
use crate::Live;
use calc_skin::{BlendStyle, ColorBlend, DrawingEdit, FormatColor};

/// The fields of one dialog that say the blend.
pub(super) struct Ids {
    pub first: FieldId,
    pub second: FieldId,
    pub style: FieldId,
    pub variant: FieldId,
    pub sample: FieldId,
}

impl Ids {
    pub(super) fn all(&self) -> [FieldId; 5] {
        [self.first, self.second, self.style, self.variant, self.sample]
    }
}

const OBJECT: Ids = Ids {
    first: "blend.first",
    second: "blend.second",
    style: "blend.style",
    variant: "blend.variant",
    sample: "blend.sample",
};

const STYLES: [(BlendStyle, &str, &str); 6] = [
    (BlendStyle::Horizontal, "horizontal", "Horizontal"),
    (BlendStyle::Vertical, "vertical", "Vertical"),
    (BlendStyle::DiagonalUp, "diagonal-up", "Diagonal up"),
    (BlendStyle::DiagonalDown, "diagonal-down", "Diagonal down"),
    (BlendStyle::FromCorner, "from-corner", "From corner"),
    (BlendStyle::FromCenter, "from-center", "From center"),
];

fn variants(style: Option<&str>) -> Vec<Choice> {
    let names = if style == Some("from-corner") {
        ["Upper left", "Upper right", "Lower left", "Lower right"]
    } else {
        ["Color 1 to color 2", "Color 2 to color 1", "Color 1 to color 2 and back", "Color 2 to color 1 and back"]
    };
    ["1", "2", "3", "4"].into_iter().zip(names).map(|(id, name)| Choice::new(id, name)).collect()
}

/// The fields, with white and the theme's first accent in them.
pub(super) fn fields(ids: &Ids, color: impl Fn() -> Kind, sample: &'static Own) -> Vec<Field> {
    vec![
        Field::new(ids.first, "Color &1:", color()),
        Field::new(ids.second, "Color &2:", color()),
        Field::new(ids.style, "Shading &styles:", Kind::DropDown(STYLES.iter().map(|(_, id, name)| Choice::new(*id, *name)).collect())),
        Field::new(ids.variant, "&Variants:", Kind::DropDown(variants(None))),
        Field::new(ids.sample, "Sample", Kind::Own(sample)),
    ]
}

/// Shows `blend`, or what a new one begins with: from white to the accent that `accent` is.
pub(super) fn show(state: &mut State, ids: &Ids, blend: Option<&ColorBlend>, accent: Option<String>) {
    let style = blend.map_or("horizontal", |blend| STYLES.iter().find(|(own, ..)| *own == blend.style).map_or("horizontal", |(_, id, _)| id));
    let color = |color| Value::Choice(Some(match color {
        FormatColor::Rgb([red, green, blue]) => format!("{red:02X}{green:02X}{blue:02X}"),
        // The workbook answers with the color that is drawn.
        FormatColor::Automatic | FormatColor::Theme { .. } => "FFFFFF".into(),
    }));
    state.set(ids.first, blend.map_or(Value::Choice(Some("FFFFFF".into())), |blend| color(blend.first)));
    state.set(ids.second, blend.map_or(Value::Choice(Some(accent.unwrap_or_else(|| "4472C4".into()))), |blend| color(blend.second)));
    state.set_choice(ids.style, style);
    state.set_choices(ids.variant, variants(Some(style)));
    state.set_choice(ids.variant, blend.map_or(1, |blend| blend.variant).to_string());
}

/// The variants have the names that fit the style.
pub(super) fn changed(state: &mut State, ids: &Ids, field: FieldId) {
    if field == ids.style {
        let names = variants(state.choice(ids.style));
        state.set_choices(ids.variant, names);
    }
}

pub(super) fn read(state: &State, ids: &Ids) -> Result<ColorBlend, String> {
    let color = |field| state.choice(field).and_then(colors::format_color).ok_or("Choose two colors.");
    let style = STYLES.iter().find(|(_, id, _)| state.choice(ids.style) == Some(*id)).ok_or("Choose a shading style.")?.0;
    let variant = state.choice(ids.variant).and_then(|text| text.parse().ok()).ok_or("Choose a variant.")?;
    Ok(ColorBlend { first: color(ids.first)?, second: color(ids.second)?, style, variant })
}

/// The blend as an SVG paint server with the id `blend`. `shown` gives the `#RRGGBB` of a color of the dialog.
pub(super) fn drawn(state: &State, ids: &Ids, shown: impl Fn(Option<&str>) -> String) -> Option<String> {
    let blend = read(state, ids).ok()?;
    let (first, second) = (shown(state.choice(ids.first)), shown(state.choice(ids.second)));
    let there = blend.variant > 2 && blend.style != BlendStyle::FromCorner;
    let turned = blend.variant % 2 == 0 && blend.style != BlendStyle::FromCorner;
    let (from, to) = if turned { (&second, &first) } else { (&first, &second) };
    let stops = if there {
        format!(r#"<stop offset="0" stop-color="{from}"/><stop offset=".5" stop-color="{to}"/><stop offset="1" stop-color="{from}"/>"#)
    } else {
        format!(r#"<stop offset="0" stop-color="{from}"/><stop offset="1" stop-color="{to}"/>"#)
    };
    let straight = |from: (u8, u8), to: (u8, u8)| {
        format!(r#"<linearGradient id="blend" x1="{}" y1="{}" x2="{}" y2="{}">{stops}</linearGradient>"#, from.0, from.1, to.0, to.1)
    };
    let around = |x: f32, y: f32, reach: f32| format!(r#"<radialGradient id="blend" cx="{x}" cy="{y}" r="{reach}">{stops}</radialGradient>"#);
    Some(match blend.style {
        BlendStyle::Horizontal => straight((0, 0), (0, 1)),
        BlendStyle::Vertical => straight((0, 0), (1, 0)),
        BlendStyle::DiagonalUp => straight((0, 0), (1, 1)),
        BlendStyle::DiagonalDown => straight((1, 0), (0, 1)),
        BlendStyle::FromCorner => around(if blend.variant % 2 == 0 { 1. } else { 0. }, if blend.variant > 2 { 1. } else { 0. }, 1.4142),
        BlendStyle::FromCenter => around(0.5, 0.5, 0.7071),
    })
}

static SAMPLE: Own = Own::drawn(|session| {
    let blend = dialog::read(session, |state| drawn(state, &OBJECT, |color| super::format_cells::css_color(color, "none"))).flatten();
    super::format_cells::fill_sample("none", blend)
});

/// More Gradients: the fill of the selected shapes, or of the part that is chosen in a chart.
pub(super) static FAMILY: Family = Family {
    spec: |_| {
        let mut fields = fields(&OBJECT, || Kind::Palette { none: "", theme: Vec::new() }, &SAMPLE);
        fields.extend(colors::object_fields());
        Spec { id: "shape-gradient", title: "Fill Effects", accept: "OK", tabs: vec![Tab { id: "gradient", label: "Gradient", fields }] }
    },
    poll: |session, _, state| {
        colors::note_objects(session, state);
        match colors::theme(session) {
            Live::Ready(theme) => {
                let accent = theme.get(4).map(|choice| choice.value.clone());
                state.set_choices(OBJECT.first, theme.clone());
                state.set_choices(OBJECT.second, theme);
                show(state, &OBJECT, None, accent);
            }
            Live::Refused(reason) => return Live::Refused(reason),
            Live::Idle => return Live::Idle,
            _ => return Live::Loading,
        }
        state.settle();
        Live::Ready(())
    },
    changed: |state, field| changed(state, &OBJECT, field),
    commit: |state, target| Ok(Commit::Edit(colors::object_change(state, target, "Shape Fill", DrawingEdit::Blend(read(state, &OBJECT)?))?)),
    ..colors::object_family("shape-gradient", "classic.shape-gradient", "More Gradients")
};
