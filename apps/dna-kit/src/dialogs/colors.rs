//! The workbook's theme colors as dialogs and menus offer them, and More Colors for the cells' fill and font.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::charts::{ActiveChart, chosen_part, object_selected};
use crate::{Live, Session};
use calc_skin::{Batch, CellFormatting, ChartEdit, ChartLook, ChartPart, DrawingEdit, FormatColor, ModelChange, SparklineEdit, SparklinePoint, TextLook, query};
use dna_skin_runtime::client::Watch;
pub use dna_skin_runtime::colors::{format_color, parse, value};
use leptos::prelude::*;

const COLOR: FieldId = "colors.color";
/// The names of the selected objects as JSON. The dialog does not show them.
const OBJECTS: FieldId = "colors.objects";
/// The chart that is selected alone and the part chosen in it, in the same way.
const PART: FieldId = "colors.chart-part";

#[derive(Clone, Copy, Default)]
struct Reading(RwSignal<Option<Watch<query::PaletteOf>>>);

/// Starts reading the theme for a dialog. [`end`] stops it.
pub(super) fn begin(session: Session) {
    end(session);
    session.local::<Reading>().0.set(Some(session.watch(query::PaletteOf {})));
}

pub(super) fn end(session: Session) {
    let reading = session.local::<Reading>().0;
    if let Some(watch) = reading.get_untracked() {
        session.unwatch(watch);
    }
    reading.set(None);
}

/// The theme colors for a [`Kind::Palette`], once the workbook has answered.
pub(super) fn theme(session: Session) -> Live<Vec<Choice>> {
    let Some(watch) = session.local::<Reading>().0.get() else { return Live::Idle };
    match session.read(watch) {
        Live::Ready(answer) => Live::Ready(answer.body.rows.into_iter().flatten()
            .map(|swatch| Choice::new(value(&swatch.color, &swatch.rgb), swatch.name)).collect()),
        Live::Refused(reason) => Live::Refused(reason),
        Live::Idle => Live::Idle,
        _ => Live::Loading,
    }
}

fn poll(session: Session, _: &Target, state: &mut State) -> Live<()> {
    match theme(session) {
        Live::Ready(theme) => state.set_choices(COLOR, theme),
        Live::Refused(reason) => return Live::Refused(reason),
        Live::Idle => return Live::Idle,
        _ => return Live::Loading,
    }
    state.settle();
    Live::Ready(())
}

const fn family(id: &'static str, command: &'static str, label: &'static str, fill: bool) -> Family {
    Family {
        id,
        command,
        label,
        chords: &[],
        when: "mode:ready && writable",
        target: Target::selection,
        spec: if fill {
            |_| spec("fill-colors", "Fill Color", "No Color")
        } else {
            |_| spec("font-colors", "Font Color", "Automatic")
        },
        begin: |session, _| begin(session),
        poll,
        end,
        enabled: Family::always,
        shown: Family::always,
        changed: Family::unlinked,
        press: Family::unlinked,
        commit: if fill {
            |state, target| commit(state, target, "Fill Color", |color| CellFormatting { fill_color: Some(color), ..Default::default() })
        } else {
            |state, target| commit(state, target, "Font Color", |color| CellFormatting { font_color: Some(color), ..Default::default() })
        },
        act: Family::no_act,
        done: Family::no_done,
        modal: true,
    }
}

/// The colors that the Home tab gives the selected cells, or the selected objects and the text in them.
const fn home_family(id: &'static str, command: &'static str, label: &'static str, fill: bool) -> Family {
    Family {
        when: "!editing && !mode:notebook-command && !mode:key-tips && writable",
        target: |session| if object_selected(session) { Target::sheet(session) } else { Target::selection(session) },
        spec: if fill {
            |_| object_spec("fill-colors", "Fill Color", "No Color")
        } else {
            |_| object_spec("font-colors", "Font Color", "Automatic")
        },
        poll: |session, target, state| {
            note_objects(session, state);
            poll(session, target, state)
        },
        shown: |_, field| field != OBJECTS && field != PART,
        commit: if fill {
            |state, target| match for_objects(state) {
                true => object(state, target, "Fill Color", DrawingEdit::Fill),
                false => commit(state, target, "Fill Color", |color| CellFormatting { fill_color: Some(color), ..Default::default() }),
            }
        } else {
            |state, target| match for_objects(state) {
                true => match picked(state)? {
                    None => Ok(Commit::Nothing),
                    color => object_change(state, target, "Font Color", DrawingEdit::Font(TextLook { color, ..Default::default() })).map(Commit::Edit),
                },
                false => commit(state, target, "Font Color", |color| CellFormatting { font_color: Some(color), ..Default::default() }),
            }
        },
        ..family(id, command, label, fill)
    }
}

/// Whether the dialog opened over selected objects ([`note_objects`]).
fn for_objects(state: &State) -> bool {
    !matches!(state.text(OBJECTS), "" | "[]") || !matches!(state.text(PART), "" | "null")
}

pub(super) static FILL: Family = home_family("fill-colors", "classic.fill-colors", "More Fill Colors", true);
pub(super) static FONT: Family = home_family("font-colors", "classic.font-colors", "More Font Colors", false);

/// The color of the lines that Draw Border draws.
pub(super) static BORDER: Family = Family {
    spec: |_| spec("border-colors", "Line Color", "Automatic"),
    commit: |state, _| Ok(picked(state)?.map_or(Commit::Nothing, Commit::LineColor)),
    ..family("border-colors", "classic.border-colors", "More Border Colors", false)
};

/// The colors of the selected sparklines: the line or the columns, and the points drawn apart. A sparkline has no
/// automatic color.
pub(super) static SPARKLINES: [Family; 7] = [
    Family {
        spec: |_| spec("sparkline-colors", "Sparkline Color", ""),
        commit: |state, target| sparkline(state, target, "Sparkline Color", None),
        ..family("sparkline-colors", "classic.sparkline-colors", "More Sparkline Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-negative-colors", "Negative Points Color", ""),
        commit: |state, target| sparkline(state, target, "Negative Points Color", Some(SparklinePoint::Negative)),
        ..family("sparkline-negative-colors", "classic.sparkline-negative-colors", "More Negative Point Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-marker-colors", "Markers Color", ""),
        commit: |state, target| sparkline(state, target, "Markers Color", Some(SparklinePoint::Markers)),
        ..family("sparkline-marker-colors", "classic.sparkline-marker-colors", "More Marker Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-high-colors", "High Point Color", ""),
        commit: |state, target| sparkline(state, target, "High Point Color", Some(SparklinePoint::High)),
        ..family("sparkline-high-colors", "classic.sparkline-high-colors", "More High Point Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-low-colors", "Low Point Color", ""),
        commit: |state, target| sparkline(state, target, "Low Point Color", Some(SparklinePoint::Low)),
        ..family("sparkline-low-colors", "classic.sparkline-low-colors", "More Low Point Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-first-colors", "First Point Color", ""),
        commit: |state, target| sparkline(state, target, "First Point Color", Some(SparklinePoint::First)),
        ..family("sparkline-first-colors", "classic.sparkline-first-colors", "More First Point Colors", false)
    },
    Family {
        spec: |_| spec("sparkline-last-colors", "Last Point Color", ""),
        commit: |state, target| sparkline(state, target, "Last Point Color", Some(SparklinePoint::Last)),
        ..family("sparkline-last-colors", "classic.sparkline-last-colors", "More Last Point Colors", false)
    },
];

/// The colors of the selected shapes, and of the outlines of shapes and pictures.
pub(super) static OBJECT_COLORS: [Family; 2] = [
    Family {
        spec: |_| object_spec("shape-fill-colors", "Shape Fill", "No Fill"),
        commit: |state, target| object(state, target, "Shape Fill", DrawingEdit::Fill),
        ..object_family("shape-fill-colors", "classic.shape-fill-colors", "More Fill Colors")
    },
    Family {
        spec: |_| object_spec("shape-outline-colors", "Shape Outline", "No Outline"),
        commit: |state, target| object(state, target, "Shape Outline", DrawingEdit::Outline),
        ..object_family("shape-outline-colors", "classic.shape-outline-colors", "More Outline Colors")
    },
];

/// The fields of [`note_objects`].
pub(super) fn object_fields() -> [Field; 2] {
    [Field::new(OBJECTS, "", Kind::Note), Field::new(PART, "", Kind::Note)]
}

/// Keeps what is selected as the dialog opens.
pub(super) fn note_objects(session: Session, state: &mut State) {
    let selection = session.selection();
    let names = selection.as_ref().and_then(|selection| selection.target.object_names()).map(|(_, names)| names);
    state.set_text(OBJECTS, serde_json::to_string(&names.unwrap_or_default()).unwrap_or_default());
    let chart = session.local::<ActiveChart>().0.get().map(|chart| (chart.name.clone(), chosen_part(session)));
    state.set_text(PART, serde_json::to_string(&chart).unwrap_or_default());
}

/// The change of the selected objects, or of the chosen part of the chart that is selected alone.
pub(super) fn object_change(state: &State, target: &Target, label: &str, change: DrawingEdit) -> Result<Batch, String> {
    const AGAIN: &str = "Select the objects again.";
    let chart: Option<(String, Option<ChartPart>)> = serde_json::from_str(state.text(PART)).map_err(|_| AGAIN)?;
    if let (Some((name, part)), Some(look)) = (chart, ChartLook::of(&change)) {
        return Ok(target.batch(label, ModelChange::ChangeChart { sheet: target.sheet, name, change: ChartEdit::Look { part, look } }));
    }
    let names = serde_json::from_str(state.text(OBJECTS)).map_err(|_| AGAIN)?;
    Ok(target.batch(label, ModelChange::ChangeDrawings { sheet: target.sheet, names, change }))
}

pub(super) const fn object_family(id: &'static str, command: &'static str, label: &'static str) -> Family {
    Family {
        when: "mode:object && writable",
        target: Target::sheet,
        poll: |session, target, state| {
            note_objects(session, state);
            poll(session, target, state)
        },
        shown: |_, field| field != OBJECTS && field != PART,
        ..family(id, command, label, false)
    }
}

fn object_spec(id: &'static str, title: &'static str, none: &'static str) -> Spec {
    let mut spec = spec(id, title, none);
    spec.tabs[0].fields.extend(object_fields());
    spec
}

fn object(state: &State, target: &Target, label: &str, edit: fn(Option<FormatColor>) -> DrawingEdit) -> Result<Commit, String> {
    let Some(color) = picked(state)? else { return Ok(Commit::Nothing) };
    let change = edit(Some(color).filter(|color| *color != FormatColor::Automatic));
    object_change(state, target, label, change).map(Commit::Edit)
}

fn sparkline(state: &State, target: &Target, label: &'static str, point: Option<SparklinePoint>) -> Result<Commit, String> {
    let Some(color) = picked(state)? else { return Ok(Commit::Nothing) };
    Ok(Commit::Edit(target.batch(label, ModelChange::EditSparklines {
        selected: target.areas.clone(),
        active: target.active,
        change: SparklineEdit::Color { point, color },
    })))
}

fn spec(id: &'static str, title: &'static str, none: &'static str) -> Spec {
    Spec {
        id,
        title,
        accept: "OK",
        tabs: vec![Tab {
            id: "colors",
            label: "Colors",
            fields: vec![Field::new(COLOR, "Color", Kind::Palette { none, theme: Vec::new() })],
        }],
    }
}

fn picked(state: &State) -> Result<Option<FormatColor>, String> {
    Ok(match state.choice(COLOR).filter(|_| state.changed(COLOR)) {
        None => None,
        Some("none") => Some(FormatColor::Automatic),
        Some(chosen) => Some(format_color(chosen).ok_or("Choose a color.")?),
    })
}

fn commit(
    state: &State, target: &Target, label: &'static str, format: fn(FormatColor) -> CellFormatting,
) -> Result<Commit, String> {
    let Some(color) = picked(state)? else { return Ok(Commit::Nothing) };
    Ok(Commit::Edit(target.batch(label, ModelChange::FormatCells {
        areas: target.areas.clone(),
        format: Box::new(format(color)),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::PaletteColor;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__a_color_of_the_palette_keeps_its_place_in_the_theme() {
        let accent = PaletteColor::Theme { index: 4, tint: -8191 };
        assert_eq!(value(&accent, "0F4761"), "theme:4:-8191:0F4761");
        assert_eq!(parse("theme:4:-8191:0F4761"), Some(accent));
        assert_eq!(format_color("theme:4:-8191:0F4761"), Some(FormatColor::Theme { index: 4, tint: -8191 }));
        assert_eq!(format_color("ff8000"), Some(FormatColor::Rgb([255, 128, 0])));
        for wrong in ["", "ff80", "ff80zz", "theme:4", "theme:x:0:FFFFFF", "automatic"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
