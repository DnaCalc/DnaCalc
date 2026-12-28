//! A dialog as a form of CalcForms: its controls from the dialog's state and layout, and what the
//! person's changes in the form mean for the state.

use super::frame::STANDARD_COLORS;
use super::layout::{Layout, PALETTE_COLUMNS, Part, Placed, Rect, marked};
use super::model::{Choice, Field, FieldId, Focus, Kind, Own, State, Value, caption};
use dna_forms::{Choose, Control, Event, Form, Kind as Drawn, Pick, Place, Value as Shown};

pub(super) const OK: &str = "dialog:ok";
pub(super) const CLOSE: &str = "dialog:cancel";
pub(super) const TABS: &str = "dialog:tabs";

/// The parts of a dialog that its family placed itself, by field.
pub(super) type Pieces = std::collections::BTreeMap<FieldId, super::piece::Piece>;

/// What an event of the form asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Change(FieldId, Value),
    Switch(FieldId),
    Press(FieldId),
    /// More Colors was chosen for this field.
    MoreColors(FieldId),
    /// The button of a box that takes cells: the dialog folds to that box.
    Fold(FieldId),
    Show(usize),
    Accept,
    Cancel,
}

fn place(at: Rect, from: Rect) -> Place {
    Place {
        x: f64::from(at.x - from.x),
        y: f64::from(at.y - from.y),
        w: f64::from(at.width),
        h: f64::from(at.height),
    }
}

fn named(control: &mut Control, attribute: &str, value: &str) {
    control.marks.push((attribute.into(), value.into()));
}

fn row_of(choices: &[Choice], value: Option<&str>) -> Shown {
    Shown::Rows(value.and_then(|value| choices.iter().position(|choice| choice.value == value)).into_iter().collect())
}

fn rows(control: &mut Control, choices: &[Choice]) {
    control.items = choices.iter().map(|choice| vec![caption(&choice.label).0]).collect();
    control.names = choices.iter().map(|choice| choice.value.clone()).collect();
}

/// The six digits of a color choice: a theme entry's value ends in them.
pub(super) fn digits(value: &str) -> Option<&str> {
    let last = value.rsplit(':').next()?;
    (last.len() == 6 && last.bytes().all(|digit| digit.is_ascii_hexdigit())).then_some(last)
}

/// The colors a field offers, under their headings, and what is chosen among them.
struct Colors {
    kind: Drawn,
    items: Vec<Vec<String>>,
    /// The choice that each color stands for.
    values: Vec<String>,
    chosen: Pick,
    /// The choice of the row without a color.
    plain: (Pick, &'static str),
}

fn colors(kind: &Kind, chosen: Option<&str>) -> Option<Colors> {
    let standard = |from: usize| STANDARD_COLORS[from..].iter().map(|(rgb, name)| Choice::new(*rgb, *name)).collect::<Vec<_>>();
    let (sections, caption, value, columns, drop) = match kind {
        Kind::Color { automatic } => (vec![("Standard Colors", standard(0))], *automatic, "auto", 6, true),
        Kind::Palette { none, theme } => {
            (vec![("Theme Colors", theme.clone()), ("Standard Colors", standard(2))], *none, "none", PALETTE_COLUMNS, false)
        }
        _ => return None,
    };
    // The row shows the color that it stands for, where it stands for one.
    let automatic = match caption {
        "Automatic" => Some(0),
        "White" => Some(0xFF_FFFF),
        _ => None,
    };
    let (mut items, mut values) = (Vec::new(), Vec::new());
    let mut add = |heading: &str, choices: &[Choice]| {
        items.push(vec![heading.to_owned()]);
        for choice in choices {
            items.push(vec![digits(&choice.value).unwrap_or("000000").to_ascii_uppercase(), choice.label.clone()]);
            values.push(choice.value.clone());
        }
    };
    for (heading, colors) in &sections {
        if !colors.is_empty() {
            add(heading, colors);
        }
    }
    let plain = (if automatic.is_some() { Pick::Automatic } else { Pick::NoColor }, value);
    // A color from neither part of the palette.
    let known = |chosen: &str| sections.iter().flat_map(|(_, colors)| colors).any(|choice| choice.value == chosen);
    if let Some(own) = chosen.filter(|chosen| *chosen != value && !known(chosen)) {
        add("Custom Color", &[Choice::new(own, format!("Custom color #{}", digits(own).unwrap_or_default()))]);
    }
    let chosen = match chosen {
        None => Pick::Nothing,
        Some(chosen) if chosen == value => plain.0,
        Some(chosen) => values.iter().position(|one| one == chosen).map_or(Pick::Nothing, Pick::Color),
    };
    let row = |shown: bool| if shown { caption.to_owned() } else { String::new() };
    let kind = Drawn::Palette {
        columns: columns as u32,
        automatic: row(automatic.is_some()),
        automatic_color: automatic.unwrap_or_default(),
        none: row(automatic.is_none()),
        more: "More Colors".into(),
        drop,
    };
    Some(Colors { kind, items, values, chosen, plain })
}

/// The control of one option of a set.
pub(super) fn option_id(field: &str, value: &str) -> String {
    format!("{field}={value}")
}

/// The control that takes the focus for a field.
pub(super) fn focus_id(state: &State, field: FieldId) -> String {
    match state.field(field).map(|field| &field.kind) {
        Some(Kind::Options(choices)) => {
            let chosen = state.choice(field).or_else(|| choices.first().map(|choice| choice.value.as_str()));
            option_id(field, chosen.unwrap_or_default())
        }
        _ => field.to_owned(),
    }
}

/// The field that placed the control itself, and the name it gave it.
pub(super) fn own<'a>(state: &State, control: &'a str) -> Option<(&'static Own, &'a str)> {
    let field = state.field(owner(state, control)?)?;
    let Kind::Own(own) = field.kind else { return None };
    Some((own, control.strip_prefix(field.id)?.strip_prefix(':')?))
}

/// The field whose control has this name.
fn owner(state: &State, control: &str) -> Option<FieldId> {
    let fields = || state.spec.tabs.iter().flat_map(|tab| &tab.fields).map(|field| field.id);
    fields().find(|id| *id == control)
        .or_else(|| fields().find(|id| control.strip_prefix(id).is_some_and(|rest| rest.starts_with(['=', ':']))))
}

pub(super) fn focus(state: &State, control: Option<&str>) -> Focus {
    match control {
        Some(TABS) => Focus::Tabs,
        Some(control) => owner(state, control).map_or(Focus::Frame, Focus::Field),
        None => Focus::Frame,
    }
}

/// The controls that stand for one placed part of a field.
fn field_controls(state: &State, field: &Field, one: &Placed, enabled: bool, pieces: &Pieces, out: &mut Vec<Control>) {
    let id = field.id;
    let at = place(one.at, Rect::default());
    let value = || Shown::Text(state.text(id).to_owned());
    let text = |lines, secret, most: u16| Drawn::Text { lines, secret, locked: false, most: most.into() };
    let main = |kind| Control::new(id, kind, at);
    let mut control = match &one.part {
        Part::Label => {
            let mut control = Control::new(format!("{id}:label"), Drawn::Label { wrap: one.lines.len() > 1 }, at);
            control.enabled = enabled;
            write_caption(&mut control, field.label, one);
            out.push(control);
            return;
        }
        Part::Note => {
            // A palette's titles are notes too, but the page draws a palette itself.
            let mut control = main(Drawn::Label { wrap: true });
            control.caption = one.lines.join("\n");
            control
        }
        Part::Check => Control { value: Shown::Flag(state.flag(id)), ..main(Drawn::Check) },
        Part::Option(value) => {
            let mut control = Control::new(option_id(id, value), Drawn::Choice { group: id.into() }, at);
            control.value = Shown::Flag(Some(state.choice(id) == Some(value.as_str())));
            named(&mut control, "value", value);
            if let Kind::Options(choices) = &field.kind
                && let Some(choice) = choices.iter().find(|choice| choice.value == *value)
            {
                write_caption(&mut control, &choice.label, one);
            }
            control.enabled = enabled;
            out.push(control);
            return;
        }
        Part::Edit => {
            let kind = match field.kind {
                Kind::Password { max_length } => text(false, true, max_length),
                Kind::Multiline { max_length } => text(true, false, max_length),
                Kind::Edit { max_length } => text(false, false, max_length),
                _ => text(false, false, 255),
            };
            let mut control = Control { value: value(), ..main(kind) };
            if field.picks.is_some() {
                control.kind = Drawn::Reference { folded: false };
                let mark = |name: &str, value: String| (name.to_owned(), value);
                control.arrow_marks = vec![
                    mark("data-field-cells", id.into()),
                    mark("aria-label", format!("Select cells: {}", caption(field.label).0)),
                    mark("title", "Select cells".into()),
                ];
            }
            control
        }
        Part::Spin => {
            let arrows = Rect { x: one.at.right() - SPIN, width: SPIN, ..one.at };
            let mut arrows = Control::new(format!("{id}:arrows"), Drawn::Spin, place(arrows, Rect::default()));
            arrows.enabled = enabled;
            let mut control = Control { value: value(), ..main(text(false, false, 255)) };
            control.place.w -= f64::from(SPIN);
            control.enabled = enabled;
            named(&mut control, "data-field", id);
            out.extend([control, arrows]);
            return;
        }
        Part::DropDown | Part::List => {
            let list = Drawn::List { columns: Vec::new(), choose: Choose::One, marks: false };
            let mut control = main(if one.part == Part::List { list } else { Drawn::Drop });
            if let Kind::DropDown(choices) | Kind::List(choices, _) = &field.kind {
                rows(&mut control, choices);
                control.value = row_of(choices, state.choice(id));
            }
            control
        }
        Part::ComboList => {
            let mut control = Control::new(format!("{id}:list"), Drawn::List { columns: Vec::new(), choose: Choose::One, marks: false }, at);
            if let Kind::Combo(choices) = &field.kind {
                rows(&mut control, choices);
                control.value = row_of(choices, Some(state.text(id)));
            }
            // The arrow keys choose in it from the box above.
            control.tab_stop = false;
            named(&mut control, "data-field-list", id);
            named(&mut control, "aria-label", &caption(field.label).0);
            control.enabled = enabled;
            out.push(control);
            return;
        }
        Part::Color | Part::Palette => {
            let Some(colors) = colors(&field.kind, state.choice(id)) else { return };
            let mut control = main(colors.kind);
            control.items = colors.items;
            control.names = colors.values;
            control.value = Shown::Color(colors.chosen);
            control
        }
        Part::Button => main(Drawn::Button { default: false }),
        Part::Toggle => {
            let pressed = state.choice(id).map(|choice| choice != "none");
            Control { value: Shown::Flag(pressed), ..main(Drawn::Toggle) }
        }
        Part::Own => {
            let Some(piece) = pieces.get(id) else { return };
            // They stand in a group that draws nothing and has the field's name.
            let mut holder = Control::new(id, Drawn::Group, at);
            holder.enabled = enabled;
            named(&mut holder, "data-field", id);
            out.push(holder);
            out.extend(piece.controls.iter().cloned().map(|mut control| {
                let named = |name: &str| format!("{id}:{name}");
                control.id = named(&control.id);
                control.parent = Some(control.parent.as_deref().map_or_else(|| id.to_owned(), named));
                control.enabled &= enabled;
                if let Drawn::Choice { group } = &mut control.kind {
                    *group = named(group);
                }
                control
            }));
            return;
        }
        Part::Group | Part::Tab(_) | Part::Accept | Part::Cancel => return,
    };
    match one.part {
        Part::Check | Part::Button | Part::Toggle => write_caption(&mut control, field.label, one),
        Part::Note => {}
        // The label beside or above it is a control of its own.
        _ => named(&mut control, "aria-label", &caption(field.label).0),
    }
    named(&mut control, "data-field", id);
    control.enabled = enabled;
    out.push(control);
}

const SPIN: f32 = 12.;

fn write_caption(control: &mut Control, label: &str, one: &Placed) {
    let (text, underlined) = marked(label);
    control.caption = if one.lines.is_empty() { text } else { one.lines.join("\n") };
    control.key = caption(label).1;
    control.underlined = underlined;
}

/// The dialog's form as it is now. `usable` says which fields can be used, `ready` whether the dialog can be.
/// `pieces`: what the families placed themselves.
pub(super) fn form(state: &State, layout: &Layout, pieces: &Pieces, usable: &dyn Fn(FieldId) -> bool, ready: bool) -> Form {
    let spec = &state.spec;
    let mut controls = Vec::new();
    if !layout.tabs.is_empty() {
        let first = layout.tabs[0].at;
        let width = layout.width - 2. * first.x;
        let mut strip = Control::new(TABS, Drawn::Tabs, place(Rect { width, ..first }, Rect::default()));
        strip.items = layout.tabs.iter().map(|tab| tab.lines.clone()).collect();
        strip.names = spec.tabs.iter().map(|tab| tab.id.to_owned()).collect();
        strip.value = Shown::Rows(vec![state.tab]);
        named(&mut strip, "aria-label", spec.title);
        controls.push(strip);
    }
    for (index, (tab, placed)) in spec.tabs.iter().zip(&layout.panels).enumerate() {
        let from = controls.len();
        let mut groups = 0;
        let mut set: Option<(FieldId, usize)> = None;
        for one in placed {
            let Some(field) = one.field.and_then(|id| tab.fields.iter().find(|field| field.id == id)) else {
                let mut group = Control::new(format!("{}:group{groups}", tab.id), Drawn::Group, place(one.at, Rect::default()));
                group.caption = one.lines.concat();
                groups += 1;
                controls.push(group);
                continue;
            };
            let enabled = ready && usable(field.id);
            let begun = controls.len();
            field_controls(state, field, one, enabled, pieces, &mut controls);
            // The options of a set stand in a group that draws nothing and has the field's name.
            if matches!(one.part, Part::Option(_)) {
                let holder = match set {
                    Some((id, holder)) if id == field.id => holder,
                    _ => {
                        let options = placed.iter().filter(|other| other.field == one.field && matches!(other.part, Part::Option(_)));
                        let area = options.map(|other| other.at).reduce(|a, b| {
                            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                            Rect { x, y, width: a.right().max(b.right()) - x, height: a.bottom().max(b.bottom()) - y }
                        }).unwrap_or(one.at);
                        let mut holder = Control::new(field.id, Drawn::Group, place(area, Rect::default()));
                        holder.enabled = enabled;
                        named(&mut holder, "data-field", field.id);
                        named(&mut holder, "role", "radiogroup");
                        named(&mut holder, "aria-label", &caption(field.label).0);
                        controls.insert(begun, holder);
                        set = Some((field.id, begun));
                        begun
                    }
                };
                let corner = controls[holder].place;
                let option = controls.last_mut().expect("the option was placed");
                option.parent = Some(field.id.into());
                option.place.x -= corner.x;
                option.place.y -= corner.y;
            }
        }
        for control in &mut controls[from..] {
            control.shown &= index == state.tab;
        }
    }
    for button in &layout.buttons {
        let accept = button.part == Part::Accept;
        let mut control = Control::new(if accept { OK } else { CLOSE }, Drawn::Button { default: accept }, place(button.at, Rect::default()));
        control.caption = button.lines.concat();
        control.enabled = !accept || (ready && state.accepts);
        named(&mut control, "data-dnacalc", if accept { "dialog-ok" } else { "dialog-cancel" });
        named(&mut control, "data-command", if accept { super::ACCEPT } else { super::CANCEL });
        controls.push(control);
    }
    Form { title: spec.title.into(), width: layout.width.into(), height: layout.height.into(), controls }
}

/// What the person asked for with an event of the form.
pub(super) fn asked(state: &State, event: &Event) -> Option<Asked> {
    let (Event::Changed { id, .. } | Event::Pressed { id } | Event::Stepped { id, .. } | Event::Opened { id, .. } | Event::Unfolded { id }) = event
    else {
        // A dialog holds no menu.
        return None;
    };
    match (id.as_str(), event) {
        (OK, Event::Pressed { .. }) => return Some(Asked::Accept),
        (CLOSE, Event::Pressed { .. }) => return Some(Asked::Cancel),
        (TABS, Event::Changed { value: Shown::Rows(rows), .. }) => return rows.first().copied().map(Asked::Show),
        _ => {}
    }
    let field = state.field(owner(state, id)?)?;
    let row = |choices: &[Choice], rows: &[usize]| Some(choices.get(*rows.first()?)?.value.clone());
    if let Event::Unfolded { .. } = event {
        return field.picks.map(|_| Asked::Fold(field.id));
    }
    Some(match (event, &field.kind) {
        (Event::Pressed { .. }, Kind::Button) | (Event::Changed { .. }, Kind::Toggle) => Asked::Press(field.id),
        (Event::Changed { .. }, Kind::Check) => Asked::Switch(field.id),
        (Event::Pressed { .. }, Kind::Color { .. } | Kind::Palette { .. }) => Asked::MoreColors(field.id),
        (Event::Changed { value: Shown::Color(pick), .. }, kind @ (Kind::Color { .. } | Kind::Palette { .. })) => {
            let colors = colors(kind, state.choice(field.id))?;
            Asked::Change(field.id, Value::Choice(Some(match pick {
                Pick::Color(at) => colors.values.get(*at)?.clone(),
                pick if *pick == colors.plain.0 => colors.plain.1.into(),
                _ => return None,
            })))
        }
        (Event::Changed { value: Shown::Flag(Some(true)), .. }, Kind::Options(_)) => {
            let value = id.strip_prefix(field.id)?.strip_prefix('=')?;
            Asked::Change(field.id, Value::Choice(Some(value.into())))
        }
        (Event::Changed { value: Shown::Rows(rows), .. }, Kind::DropDown(choices) | Kind::List(choices, _)) => {
            Asked::Change(field.id, Value::Choice(Some(row(choices, rows)?)))
        }
        // The first press of the double click has chosen the entry.
        (Event::Opened { .. }, Kind::List(..)) if field.accepts => Asked::Accept,
        (Event::Changed { value: Shown::Rows(rows), .. }, Kind::Combo(choices)) => {
            Asked::Change(field.id, Value::Text(row(choices, rows)?))
        }
        (Event::Changed { value: Shown::Text(text), .. }, kind) if kind.takes_text() || matches!(kind, Kind::Combo(_)) => {
            Asked::Change(field.id, Value::Text(text.clone()))
        }
        (Event::Stepped { up, .. }, Kind::Spin { min, max }) => {
            let next = match state.number(field.id) {
                Some(number) => number.saturating_add(if *up { 1 } else { -1 }),
                None => 0,
            };
            Asked::Change(field.id, Value::Text(next.clamp(*min, *max).to_string()))
        }
        _ => return None,
    })
}

/// What Up and Down ask for in the box of a field that has arrows or a list beside it.
pub(super) fn stepped(state: &State, control: &str, up: bool) -> Option<Asked> {
    let field = state.field(control)?;
    match &field.kind {
        Kind::Spin { .. } => asked(state, &Event::Stepped { id: format!("{control}:arrows"), up }),
        Kind::Combo(choices) => {
            let now = choices.iter().position(|choice| choice.value == state.text(field.id));
            let next = match now {
                Some(at) if up => at.checked_sub(1)?,
                Some(at) => at + 1,
                None => 0,
            };
            Some(Asked::Change(field.id, Value::Text(choices.get(next)?.value.clone())))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{layout, tests::SIZES};
    use super::super::model::{Spec, Tab};
    use super::*;

    static OWN: Own = Own::drawn(|_| piece());

    fn piece() -> super::super::piece::Piece {
        let mut piece = super::super::piece::Piece::default();
        piece.put("box", Drawn::Check, 4., 5., 60., 12.);
        piece
    }

    fn dialog() -> State {
        let kinds = Kind::Options(vec![Choice::new("all", "&All"), Choice::new("some", "&Some")]);
        let list = Kind::DropDown(vec![Choice::new("between", "Between"), Choice::new("not-between", "Not between")]);
        let spec = Spec {
            id: "test",
            title: "Test",
            tabs: vec![
                Tab { id: "one", label: "One", fields: vec![
                    Field::new("what", "", kinds).in_group("What"),
                    Field::new("rule", "&Rule:", list),
                    Field::new("days", "&Days:", Kind::Spin { min: 0, max: 5 }),
                    Field::new("size", "S&ize:", Kind::Combo(Choice::plain(&["8", "10"]))),
                ] },
                Tab { id: "two", label: "Two", fields: vec![Field::new("own", "", Kind::Own(&OWN)), Field::new("wrap", "&Wrap", Kind::Check)] },
            ],
            accept: "OK",
        };
        let choice = |value: &str| Value::Choice(Some(value.into()));
        State::new(spec, [("what", choice("some")), ("rule", choice("not-between")), ("days", Value::Text("5".into())), ("size", Value::Text("8".into()))])
    }

    fn drawn(state: &State) -> Form {
        form(state, &layout(&state.spec, &|_| true, SIZES), &Pieces::from([("own", piece())]), &|id| id != "wrap", true)
    }

    fn control<'a>(form: &'a Form, id: &str) -> &'a Control {
        form.controls.iter().find(|control| control.id == id).unwrap_or_else(|| panic!("no {id}: {form:?}"))
    }

    #[test]
    fn dc_sei2d__a_dialog_becomes_a_form_with_its_values_and_names() {
        let mut state = dialog();
        let shown = drawn(&state);
        let mut names: Vec<_> = shown.controls.iter().map(|control| &control.id).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "every control has a name of its own");

        let some = control(&shown, "what=some");
        assert_eq!((some.value.clone(), some.key, some.parent.as_deref()), (Shown::Flag(Some(true)), Some('s'), Some("what")));
        let holder = control(&shown, "what");
        assert!(holder.marks.contains(&("data-field".into(), "what".into())) && holder.caption.is_empty());
        assert_eq!((control(&shown, "what=all").place.x, control(&shown, "what=all").place.y), (0., 0.));
        let rule = control(&shown, "rule");
        assert_eq!((rule.value.clone(), rule.names[1].as_str()), (Shown::Rows(vec![1]), "not-between"));
        assert_eq!(control(&shown, "rule:label").key, Some('r'));
        let (days, arrows) = (control(&shown, "days").place, control(&shown, "days:arrows").place);
        assert_eq!(days.x + days.w, arrows.x);
        assert!(!control(&shown, "own").shown && !control(&shown, "own:box").shown);
        assert_eq!(control(&shown, "own:box").parent.as_deref(), Some("own"));

        state.show(1);
        let shown = drawn(&state);
        assert!(control(&shown, "own").shown && !control(&shown, "rule").shown);
        assert!(!control(&shown, "wrap").enabled && control(&shown, OK).enabled);
        state.accepts = false;
        assert!(!control(&drawn(&state), OK).enabled);
    }

    #[test]
    fn dc_p1ef1_18__a_box_that_takes_cells_ends_in_a_button_that_folds_the_dialog() {
        let mut state = dialog();
        state.spec.tabs[0].fields.push(Field::new("cells", "&Cells:", Kind::Edit { max_length: 255 }).picks(super::super::Picks::Cells));
        let shown = drawn(&state);
        let edit = control(&shown, "cells");
        assert_eq!(edit.kind, Drawn::Reference { folded: false });
        assert_eq!(asked(&state, &Event::Unfolded { id: "cells".into() }), Some(Asked::Fold("cells")));
        // Folded, the box is all that shows, and as wide as the dialog.
        let folded = shown.folded_to("cells");
        assert_eq!(folded.controls.iter().filter(|control| control.shown).map(|control| control.id.as_str()).collect::<Vec<_>>(), ["cells"]);
        assert!(folded.height < 30. && folded.width == shown.width && control(&folded, "cells").place.w > edit.place.w);
        assert_eq!(asked(&state, &Event::Changed { id: "cells".into(), value: Shown::Text("A1".into()) }), Some(Asked::Change("cells", Value::Text("A1".into()))));
    }

    #[test]
    fn dc_sei2d__what_the_person_does_in_the_form_reaches_the_field_that_it_belongs_to() {
        let state = dialog();
        let changed = |id: &str, value| asked(&state, &Event::Changed { id: id.into(), value });
        let pressed = |id: &str| asked(&state, &Event::Pressed { id: id.into() });
        let step = |up| asked(&state, &Event::Stepped { id: "days:arrows".into(), up });
        let twice = |state: &State| asked(state, &Event::Opened { id: "names".into(), row: 1 });
        let mut listed = dialog();
        listed.spec.tabs[0].fields.push(Field::new("names", "&Names:", Kind::List(Choice::plain(&["Rate", "Term"]), 4)));
        assert_eq!(twice(&listed), None);
        listed.spec.tabs[0].fields.last_mut().unwrap().accepts = true;
        assert_eq!(twice(&listed), Some(Asked::Accept));
        assert_eq!(changed("what=all", Shown::Flag(Some(true))), Some(Asked::Change("what", Value::Choice(Some("all".into())))));
        assert_eq!(changed("what=some", Shown::Flag(Some(false))), None);
        assert_eq!(changed("rule", Shown::Rows(vec![0])), Some(Asked::Change("rule", Value::Choice(Some("between".into())))));
        assert_eq!(changed("wrap", Shown::Flag(Some(true))), Some(Asked::Switch("wrap")));
        assert_eq!(changed("days", Shown::Text("3".into())), Some(Asked::Change("days", Value::Text("3".into()))));
        assert_eq!(step(false), Some(Asked::Change("days", Value::Text("4".into()))));
        assert_eq!(step(true), Some(Asked::Change("days", Value::Text("5".into()))));
        assert_eq!(stepped(&state, "days", false), step(false));
        assert_eq!(stepped(&state, "rule", false), None);
        assert_eq!(stepped(&state, "size", false), Some(Asked::Change("size", Value::Text("10".into()))));
        assert_eq!(stepped(&state, "size", true), None);
        assert_eq!(changed(TABS, Shown::Rows(vec![1])), Some(Asked::Show(1)));
        assert_eq!((pressed(OK), pressed(CLOSE)), (Some(Asked::Accept), Some(Asked::Cancel)));
        assert_eq!(focus(&state, Some("what=all")), Focus::Field("what"));
        assert_eq!(focus(&state, Some(TABS)), Focus::Tabs);
        assert_eq!(focus(&state, Some(OK)), Focus::Frame);
        assert_eq!(focus_id(&state, "what"), "what=some");
    }

    #[test]
    fn dc_sei2d__a_field_of_colors_gives_and_takes_the_choices_of_its_dialog() {
        let theme = vec![Choice::new("theme:0:0:FFFFFF", "Background 1"), Choice::new("theme:4:-8191:0F4761", "Accent 1, Darker 25%")];
        let field = |id, kind| Field::new(id, "", kind);
        let spec = Spec {
            id: "colors",
            title: "Colors",
            tabs: vec![Tab { id: "one", label: "One", fields: vec![
                field("tab", Kind::Palette { none: "No Color", theme }),
                field("font", Kind::Color { automatic: "Automatic" }),
                field("bar", Kind::Color { automatic: "White" }),
            ] }],
            accept: "OK",
        };
        let choice = |value: &str| Value::Choice(Some(value.into()));
        let state = State::new(spec, [("tab", choice("theme:4:-8191:0F4761")), ("font", choice("12AB3F")), ("bar", choice("auto"))]);
        let shown = drawn(&state);
        assert_eq!(control(&shown, "tab").value, Shown::Color(Pick::Color(1)));
        assert_eq!(control(&shown, "bar").value, Shown::Color(Pick::Automatic));
        let font = control(&shown, "font");
        assert_eq!((font.value.clone(), font.names.last().unwrap().as_str()), (Shown::Color(Pick::Color(12)), "12AB3F"));
        assert_eq!(font.items.last().unwrap()[0], "12AB3F");
        let picked = |id: &str, pick| asked(&state, &Event::Changed { id: id.into(), value: Shown::Color(pick) });
        assert_eq!(picked("tab", Pick::Color(0)), Some(Asked::Change("tab", choice("theme:0:0:FFFFFF"))));
        assert_eq!(picked("tab", Pick::Color(2)), Some(Asked::Change("tab", choice("C00000"))));
        assert_eq!(picked("tab", Pick::NoColor), Some(Asked::Change("tab", choice("none"))));
        assert_eq!(picked("font", Pick::Automatic), Some(Asked::Change("font", choice("auto"))));
        assert_eq!(picked("font", Pick::NoColor), None);
        assert_eq!(asked(&state, &Event::Pressed { id: "tab".into() }), Some(Asked::MoreColors("tab")));
    }
}
