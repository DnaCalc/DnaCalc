//! `DIALOG.BOX`: a dialog box that a table of items describes, as Excel 4 had them and the C API still has (dc-yovfx).
//!
//! The table has a row for each item and a first one for the box itself: the kind of item, its place, its size, its text
//! and what it begins with. The answer is the table with what the person chose, or FALSE. The program shows the box with
//! DNA Calc's own forms: this makes the form as JSON (`apps/dna-forms/src/wire.rs`) and hears what the person did in it.
//! What each kind begins with and gives back are the answers of Excel 16.0.20729 of 26 Dec 2026.

use calc_value::{CalcArray, CalcValue, ExcelText, WorksheetErrorCode};
use serde_json::{Value as Json, json};

/// What the program does after [`Dialog::hear`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogStep {
    /// Wait for what the person does next.
    Wait,
    /// Show this form in place of the one before, after the message if there is one.
    Show { form: String, message: Option<String> },
    Close,
}

/// Shows a form as a dialog box and waits: it calls the function with each event of the form, until that says
/// [`DialogStep::Close`]. `false` in a program that can't, or whose window has closed meanwhile.
pub type ShowDialog = std::rc::Rc<dyn Fn(&str, &mut dyn FnMut(&str) -> DialogStep) -> bool>;

/// Between the text of a formula or a reference in A1 notation, as a person writes it, and in R1C1, as the table has it.
pub(crate) trait Notation {
    fn to_a1(&self, r1c1: &str) -> Option<String>;
    /// `absolute`: as in `R3C2`, else relative to the active cell.
    fn to_r1c1(&self, a1: &str, absolute: bool) -> Option<String>;
}

/// The kinds of items, without the 100 of one that ends the dialog at once and the 200 of a dimmed one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Button { accepts: bool, default: bool },
    Label,
    Edit(Edit),
    Options,
    Option,
    Check,
    Group,
    /// `linked` to the edit box before it.
    List { linked: bool, drops: bool },
    Help,
    /// A number that is no kind of item. Excel leaves it out.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edit {
    Text,
    Integer,
    Number,
    Formula,
    Reference,
}

struct Item {
    kind: Kind,
    trigger: bool,
    enabled: bool,
    /// Horizontal units are an eighth, vertical ones a twelfth of a letter.
    place: [Option<f64>; 4],
    text: String,
    rows: Vec<String>,
    /// What a box has in it now.
    typed: String,
    /// The chosen row or option, from 0.
    chosen: Option<usize>,
    checked: bool,
    /// The person changed it, so that the table gets a new value.
    changed: bool,
}

pub(crate) struct Dialog {
    table: Vec<Vec<CalcValue>>,
    items: Vec<Item>,
    title: String,
    size: [Option<f64>; 2],
    /// The item that has the keys first.
    first: Option<usize>,
    answer: Option<CalcValue>,
}

/// Points for one unit, with the letters of DNA Calc's forms.
const ACROSS: f64 = 0.656;
const DOWN: f64 = 0.9375;

fn given(value: &CalcValue) -> Option<&CalcValue> {
    Some(value).filter(|value| !value.is_missing() && !value.is_empty())
}

/// A number, or a text that is one.
fn number(value: &CalcValue) -> Option<f64> {
    value.as_number().or_else(|| value.as_text()?.to_string_lossy().trim().parse().ok())
}

fn words(value: &CalcValue) -> String {
    if let Some(yes) = value.as_logical() {
        return if yes { "TRUE" } else { "FALSE" }.into();
    }
    value.as_text().map(|text| text.to_string_lossy()).or_else(|| Some(value.as_number()?.to_string())).unwrap_or_default()
}

fn text(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(text))
}

/// A caption without the marks of its access key, and that key.
fn caption(text: &str) -> (String, Option<char>) {
    let (mut shown, mut key, mut letters) = (String::new(), None, text.chars());
    while let Some(letter) = letters.next() {
        match letter {
            '&' => {
                let Some(next) = letters.next() else { break };
                key = key.or(Some(next).filter(|next| *next != '&'));
                shown.push(next);
            }
            letter => shown.push(letter),
        }
    }
    (shown, key)
}

impl Kind {
    fn of(number: f64) -> Option<Self> {
        Some(match number as i32 {
            1 => Self::Button { accepts: true, default: true },
            2 => Self::Button { accepts: false, default: false },
            3 => Self::Button { accepts: true, default: false },
            4 => Self::Button { accepts: false, default: true },
            5 => Self::Label,
            6 => Self::Edit(Edit::Text),
            7 => Self::Edit(Edit::Integer),
            8 => Self::Edit(Edit::Number),
            9 => Self::Edit(Edit::Formula),
            10 => Self::Edit(Edit::Reference),
            11 => Self::Options,
            12 => Self::Option,
            13 => Self::Check,
            14 => Self::Group,
            15 => Self::List { linked: false, drops: false },
            16 => Self::List { linked: true, drops: false },
            21 => Self::List { linked: false, drops: true },
            22 => Self::List { linked: true, drops: true },
            24 => Self::Help,
            17..=20 | 23 => return None,
            _ => Self::Nothing,
        })
    }
}

impl Dialog {
    /// `list` gives the values of a name. An error says why Excel, or DNA Calc, does not show the box.
    pub(crate) fn new(table: &CalcArray, list: impl Fn(&str) -> Option<CalcValue>, notation: &dyn Notation) -> Result<Self, String> {
        if table.shape().cols != 7 {
            return Err("the table of a dialog box has 7 columns".into());
        }
        let cells: Vec<_> = table.iter_row_major().cloned().collect();
        let table: Vec<Vec<CalcValue>> = cells.chunks(7).map(<[_]>::to_vec).collect();
        let mut items: Vec<Item> = Vec::new();
        for (at, row) in table.iter().enumerate().skip(1) {
            let wrong = |what: &str| Err(format!("item {at} of the dialog box {what}"));
            let Some(code) = number(&row[0]).filter(|code| *code >= 0.) else { return wrong("has no number for its kind") };
            let known = matches!(code as i32, 1..=24 | 101..=124 | 201..=224);
            let Some(kind) = Kind::of(if known { code % 100. } else { 99. }) else {
                return wrong("is a picture or a list of files, which are not modelled (dc-yovfx)");
            };
            let start = given(&row[6]);
            let broken = start.is_some_and(|start| start.as_error().is_some());
            let mut item = Item {
                kind,
                trigger: known && (100. ..200.).contains(&code),
                enabled: !(known && code >= 200.),
                place: [1, 2, 3, 4].map(|column| given(&row[column]).and_then(number)),
                text: words(&row[5]),
                rows: Vec::new(),
                typed: String::new(),
                chosen: None,
                checked: false,
                changed: false,
            };
            match kind {
                Kind::Edit(edit) => {
                    let begins = start.filter(|_| !broken).map(words).unwrap_or_default();
                    if matches!(edit, Edit::Integer | Edit::Number) && !begins.is_empty() && begins.trim().parse::<f64>().is_err() {
                        return wrong("begins with a text that is no number");
                    }
                    let read = matches!(edit, Edit::Formula) && begins.starts_with('=')
                        || matches!(edit, Edit::Reference) && !begins.is_empty() && !calc_xll_values::is_address(&begins);
                    item.typed = if read { notation.to_a1(&begins).ok_or_else(|| format!("item {at} of the dialog box begins with {begins}, which can't be read"))? } else { begins };
                }
                Kind::Options if !broken => item.chosen = Some(start.map_or(Some(1.), number).filter(|own| *own >= 1.).map_or(usize::MAX, |own| own as usize - 1)),
                Kind::Option => {
                    let Some(owner) = items.iter_mut().rfind(|own| own.kind != Kind::Option).filter(|own| own.kind == Kind::Options) else {
                        return wrong("is an option without a group of options before it");
                    };
                    owner.rows.push(item.text.clone());
                    item.trigger |= owner.trigger;
                }
                Kind::Check if !broken => match start.map_or(Some(false), |own| own.as_logical().or_else(|| number(own).map(|own| own != 0.))) {
                    Some(yes) => item.checked = yes,
                    None => return wrong("begins with a text that is neither TRUE nor FALSE"),
                },
                Kind::List { linked, .. } => {
                    let Some(rows) = list(&item.text) else { return wrong("is a list of a name that the add-in has not set") };
                    item.rows = rows.as_array().map_or_else(|| vec![words(&rows)], |rows| rows.iter_row_major().map(words).collect());
                    item.chosen = match start {
                        None => Some(0),
                        Some(own) => number(own).filter(|own| *own >= 1.).map(|own| own as usize - 1),
                    }
                    .filter(|own| *own < item.rows.len());
                    if linked {
                        let begins = item.chosen.map(|own| item.rows[own].clone());
                        let Some(edit) = items.last_mut().filter(|own| matches!(own.kind, Kind::Edit(_))) else {
                            return wrong("is a list for an edit box, and none stands before it");
                        };
                        if let Some(begins) = begins {
                            (edit.typed, edit.changed) = (begins, true);
                        }
                    }
                }
                _ => {}
            }
            items.push(item);
        }
        if items.iter().any(|own| own.kind == Kind::Options && own.chosen.is_some_and(|chosen| chosen >= own.rows.len())) {
            return Err("a group of options of the dialog box begins with one that it does not have".into());
        }
        let first = &table[0];
        Ok(Self {
            title: words(&first[5]),
            size: [3, 4].map(|column| given(&first[column]).and_then(number)),
            first: given(&first[6]).and_then(number).filter(|own| *own >= 1. && *own <= items.len() as f64).map(|own| own as usize - 1),
            items,
            table,
            answer: None,
        })
    }

    pub(crate) fn answer(self) -> CalcValue {
        self.answer.unwrap_or_else(|| CalcValue::logical(false))
    }

    /// The group of options that an option belongs to, and which one of them it is.
    fn owner(&self, option: usize) -> (usize, usize) {
        let owner = self.items[..option].iter().rposition(|own| own.kind == Kind::Options).expect("it was seen when the table was read");
        (owner, option - owner - 1)
    }

    /// Where each item is, in points, and the size of the whole. One without a place stands below the one before it.
    fn places(&self) -> (Vec<[f64; 4]>, [f64; 2]) {
        let mut places: Vec<[f64; 4]> = Vec::new();
        let (mut x, mut y) = (10., 10.);
        // The group box without a size that is open: it reaches around what follows it without a place.
        let mut open: Option<usize> = None;
        for item in &self.items {
            let long = caption(&item.text).0.chars().count() as f64 * 8.;
            let [width, height, gap] = match item.kind {
                Kind::Button { .. } | Kind::Help => [(long + 20.).max(68.), 19., 5.],
                Kind::Label => [long + 8., 15., 3.],
                Kind::Edit(_) => [160., 18., 5.],
                Kind::Option | Kind::Check => [long + 28., 15., 2.],
                Kind::List { drops: true, .. } => [160., 18., 5.],
                Kind::List { drops: false, .. } => [160., 84., 5.],
                Kind::Group => [long + 40., 24., 5.],
                Kind::Options | Kind::Nothing => [0., 0., 0.],
            };
            let own = item.place[0].is_none() && item.place[1].is_none();
            let left = item.place[0].unwrap_or(x);
            let top = item.place[1].unwrap_or(y);
            // The height of a drop-down is that of its open list.
            let high = if matches!(item.kind, Kind::List { drops: true, .. }) { height } else { item.place[3].unwrap_or(height) };
            let place = [left, top, item.place[2].unwrap_or(width), high];
            places.push(place);
            match item.kind {
                Kind::Options | Kind::Nothing => {}
                Kind::Group => {
                    open = (item.place[2].is_none() || item.place[3].is_none()).then(|| places.len() - 1);
                    (x, y) = (left + 8., top + 15.);
                }
                _ => {
                    if own && let Some(group) = open {
                        let around = &mut places[group];
                        around[2] = around[2].max(left + place[2] + 8. - around[0]);
                        around[3] = around[3].max(top + high + 6. - around[1]);
                    } else if !own {
                        open = None;
                    }
                    (x, y) = (left, top + high + gap);
                }
            }
        }
        let far = |side: usize| places.iter().map(|place| place[side] + place[side + 2]).fold(40., f64::max) + 10.;
        let size = [self.size[0].unwrap_or_else(|| far(0)) * ACROSS, self.size[1].unwrap_or_else(|| far(1)) * DOWN];
        (places.into_iter().map(|[x, y, w, h]| [x * ACROSS, y * DOWN, w * ACROSS, h * DOWN]).collect(), size)
    }

    /// The button that Enter presses.
    fn default(&self) -> Option<usize> {
        self.items.iter().position(|own| own.enabled && matches!(own.kind, Kind::Button { default: true, .. }))
    }

    /// The control that takes the keys for an item.
    fn focus(&self, at: usize) -> Option<usize> {
        match self.items[at].kind {
            Kind::Options => self.items[at].chosen.map(|chosen| at + 1 + chosen),
            Kind::Label | Kind::Group | Kind::Nothing => None,
            Kind::List { linked: true, drops: true } => Some(at - 1),
            _ => Some(at),
        }
    }

    /// The form as it is now. `focus` beside it names the control that gets the keys.
    pub(crate) fn form(&self) -> String {
        let (places, size) = self.places();
        let default = self.default();
        let mut controls = Vec::new();
        for (at, item) in self.items.iter().enumerate() {
            let (words, key) = caption(&item.text);
            let mut control = json!({ "id": format!("item{}", at + 1), "place": places[at], "enabled": item.enabled });
            let mut set = |parts: Json| control.as_object_mut().expect("it is an object").extend(parts.as_object().expect("so is this").clone());
            let captioned = json!({ "caption": words, "key": key.map(String::from).unwrap_or_default() });
            match item.kind {
                Kind::Button { .. } | Kind::Help => {
                    set(json!({ "kind": "button", "default": default == Some(at) }));
                    set(captioned);
                }
                Kind::Label => {
                    set(json!({ "kind": "label", "wrap": item.place[3].is_some() }));
                    set(captioned);
                }
                // The edit box of a drop-down list is one control with it.
                Kind::Edit(_) => match self.items.get(at + 1).filter(|next| next.kind == Kind::List { linked: true, drops: true }) {
                    Some(list) => set(json!({ "kind": "combo", "value": item.typed, "items": list.rows })),
                    None => set(json!({ "kind": "text", "value": item.typed })),
                },
                Kind::Option => {
                    let (owner, which) = self.owner(at);
                    set(json!({ "kind": "choice", "group": format!("item{}", owner + 1), "value": self.items[owner].chosen == Some(which) }));
                    set(captioned);
                }
                Kind::Check => {
                    set(json!({ "kind": "check", "value": item.checked }));
                    set(captioned);
                }
                Kind::Group => set(json!({ "kind": "group", "caption": words })),
                Kind::List { linked: true, drops: true } | Kind::Options | Kind::Nothing => continue,
                Kind::List { drops, .. } => set(json!({ "kind": if drops { "drop" } else { "list" }, "items": item.rows, "value": item.chosen })),
            }
            controls.push(control);
        }
        let first = self.first.and_then(|own| self.focus(own)).map(|own| format!("item{}", own + 1));
        json!({ "form": { "title": self.title, "width": size[0], "height": size[1], "controls": controls }, "focus": first }).to_string()
    }

    /// The person did something in the form.
    pub(crate) fn hear(&mut self, event: &str, notation: &dyn Notation) -> DialogStep {
        let event: Json = serde_json::from_str(event).unwrap_or_default();
        let at = event["id"].as_str().and_then(|id| id.strip_prefix("item")?.parse::<usize>().ok()).and_then(|at| at.checked_sub(1)).filter(|at| *at < self.items.len());
        match (event["event"].as_str(), at) {
            (Some("cancel" | "closing"), _) => DialogStep::Close,
            (Some("accept"), _) => self.default().map_or(DialogStep::Wait, |at| self.press(at, notation)),
            (Some("pressed"), Some(at)) => self.press(at, notation),
            (Some("changed"), Some(at)) => self.change(at, &event["value"], notation),
            _ => DialogStep::Wait,
        }
    }

    fn press(&mut self, at: usize, notation: &dyn Notation) -> DialogStep {
        match self.items[at].kind {
            Kind::Button { accepts: true, .. } => self.finish(at, notation),
            Kind::Button { .. } => DialogStep::Close,
            _ => DialogStep::Wait,
        }
    }

    fn change(&mut self, at: usize, value: &Json, notation: &dyn Notation) -> DialogStep {
        let row = value.as_u64().or_else(|| value.as_array()?.first()?.as_u64()).map(|row| row as usize);
        let item = &mut self.items[at];
        item.changed = true;
        let mut shows = false;
        match item.kind {
            Kind::Edit(_) => item.typed = value.as_str().unwrap_or_default().to_owned(),
            Kind::Check => item.checked = value.as_bool().unwrap_or(false),
            Kind::Option => {
                // The one that is no longer chosen reports it too.
                if value.as_bool() != Some(true) {
                    return DialogStep::Wait;
                }
                let (owner, which) = self.owner(at);
                let owner = &mut self.items[owner];
                (owner.chosen, owner.changed) = (Some(which), true);
            }
            Kind::List { linked, .. } => {
                item.chosen = row.filter(|row| *row < item.rows.len());
                let chosen = item.chosen.map(|row| item.rows[row].clone());
                if let Some(chosen) = chosen.filter(|_| linked) {
                    (self.items[at - 1].typed, self.items[at - 1].changed) = (chosen, true);
                    // The keys stay where they are.
                    self.first = None;
                    shows = true;
                }
            }
            _ => {}
        }
        if self.items[at].trigger {
            return self.finish(at, notation);
        }
        if shows { DialogStep::Show { form: self.form(), message: None } } else { DialogStep::Wait }
    }

    /// Fill in the table, with the number of the item that ended the dialog.
    fn finish(&mut self, by: usize, notation: &dyn Notation) -> DialogStep {
        let mut table = self.table.clone();
        for (at, item) in self.items.iter().enumerate() {
            let cell = &mut table[at + 1][6];
            match read(item, cell, notation) {
                Ok(Some(value)) => *cell = value,
                Ok(None) => {}
                Err(why) => {
                    self.first = Some(at);
                    return DialogStep::Show { form: self.form(), message: Some(why.into()) };
                }
            }
        }
        table[0][6] = CalcValue::number(by as f64 + 1.);
        self.answer = CalcArray::from_rows(table).map(CalcValue::array);
        DialogStep::Close
    }
}

/// What an item has now for the last column, `None` where that stays as it was.
fn read(item: &Item, began: &CalcValue, notation: &dyn Notation) -> Result<Option<CalcValue>, &'static str> {
    let count = |chosen: Option<usize>| chosen.map_or(CalcValue::error(WorksheetErrorCode::NA), |own| CalcValue::number(own as f64 + 1.));
    Ok(Some(match item.kind {
        Kind::Edit(Edit::Reference) if item.typed.is_empty() => text(""),
        Kind::Edit(_) if item.typed.is_empty() => CalcValue::empty(),
        Kind::Edit(Edit::Text) => text(&item.typed),
        Kind::Edit(Edit::Integer) => {
            let typed = item.typed.trim();
            let whole = if typed.is_empty() { Some(0.) } else { typed.parse::<f64>().ok() };
            let fits = whole.filter(|own| own.fract() == 0. && (-32_765. ..=32_767.).contains(own));
            CalcValue::number(fits.ok_or("Integer is not valid.")?)
        }
        Kind::Edit(Edit::Number) => {
            let typed = item.typed.trim().parse::<f64>().ok().filter(|own| own.is_finite());
            CalcValue::number(typed.ok_or("Number is not valid.")?)
        }
        Kind::Edit(Edit::Formula) => {
            let typed = &item.typed;
            text(&match typed.strip_prefix('=') {
                Some(formula) if !formula.is_empty() => notation.to_r1c1(typed, false).ok_or("Formula is not valid.")?,
                None if typed.trim().is_empty() => return Err("Formula is not valid."),
                None if typed.trim().parse::<f64>().is_ok() => format!("={}", typed.trim()),
                _ => format!("=\"{}\"", typed.replace('"', "\"\"")),
            })
        }
        Kind::Edit(Edit::Reference) => {
            let typed = item.typed.trim();
            let read = calc_xll_values::is_address(typed).then(|| notation.to_r1c1(&format!("={}", typed.trim_start_matches('=')), true)).flatten();
            text(read.ok_or("Reference is not valid.")?.trim_start_matches('='))
        }
        Kind::Check if began.as_error().is_some() && !item.changed => return Ok(None),
        Kind::Check => CalcValue::logical(item.checked),
        // The name of several chosen rows stays as it is.
        Kind::List { linked: false, .. } if !item.changed && given(began).is_some_and(|own| number(own).is_none() && own.as_error().is_none()) => return Ok(None),
        // A list for an edit box gives its choice there.
        Kind::List { linked: true, .. } => CalcValue::error(WorksheetErrorCode::NA),
        Kind::List { .. } | Kind::Options => count(item.chosen),
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B3 is R3C2, and the active cell is A1.
    struct Fixed;
    impl Notation for Fixed {
        fn to_a1(&self, r1c1: &str) -> Option<String> {
            Some(r1c1.replace("R1C1", "$A$1"))
        }
        fn to_r1c1(&self, a1: &str, absolute: bool) -> Option<String> {
            (!a1.contains('?')).then(|| match absolute {
                true => a1.to_uppercase().replace("$A$1", "R1C1").replace("A1", "R1C1").replace("B3", "R3C2"),
                false => a1.to_uppercase().replace("$A$1", "R1C1").replace("B1", "RC[1]"),
            })
        }
    }

    /// `#` begins a number, `!` a logical value, and `~` is `#N/A`.
    fn table(rows: &str) -> CalcArray {
        let cell = |own: &str| match (own.get(..1), own) {
            (None, _) => CalcValue::empty(),
            (Some("#"), own) => CalcValue::number(own[1..].parse().unwrap()),
            (Some("!"), own) => CalcValue::logical(own == "!T"),
            (Some("~"), _) => CalcValue::error(WorksheetErrorCode::NA),
            (_, own) => text(own),
        };
        CalcArray::from_rows(rows.split('|').map(|row| row.split(';').map(cell).collect()).collect()).unwrap()
    }

    fn list(name: &str) -> Option<CalcValue> {
        (name == "LIST").then(|| CalcValue::array(table("Bake|Broil|#3")))
    }

    fn dialog(items: &str) -> Result<Dialog, String> {
        Dialog::new(&table(&format!(";;;#300;#200;Test;|{items}|#1;#200;#10;#70;;OK;")), list, &Fixed)
    }

    /// The last column after these events and OK, as Excel gives it.
    fn after(items: &str, events: &[&str]) -> Vec<CalcValue> {
        let mut dialog = dialog(items).unwrap_or_else(|why| panic!("{items}: {why}"));
        let closed = events.iter().chain(&[r#"{"event":"accept"}"#]).any(|event| dialog.hear(event, &Fixed) == DialogStep::Close);
        assert!(closed, "{items}");
        let answer = dialog.answer();
        let answer = answer.as_array().unwrap_or_else(|| panic!("{items}: FALSE"));
        answer.iter_row_major().skip(6).step_by(7).cloned().collect()
    }

    fn typed(id: usize, value: &str) -> String {
        json!({ "event": "changed", "id": format!("item{id}"), "value": value }).to_string()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_kind_of_item_gives_back_what_excel_does() {
        let number = CalcValue::number;
        let none = || CalcValue::error(WorksheetErrorCode::NA);
        for (item, expected) in [
            ("#7;;;;;;#12", number(12.)), ("#8;;;;;;#1.5", number(1.5)), ("#6;;;;;;#5", text("5")), ("#6;;;;;;!T", text("TRUE")), ("#6;;;;;;~", CalcValue::empty()),
            ("#9;;;;;;=1+1", text("=1+1")), ("#9;;;;;;#3", text("=3")), ("#9;;;;;;=R1C1+1", text("=R1C1+1")), ("#10;;;;;;R1C1", text("R1C1")), ("#10;;;;;;A1", text("R1C1")),
            ("#6;;;;;;", CalcValue::empty()), ("#7;;;;;;", CalcValue::empty()), ("#8;;;;;;", CalcValue::empty()), ("#9;;;;;;", CalcValue::empty()), ("#10;;;;;;", text("")),
            ("#13;;;;;Box;!T", CalcValue::logical(true)), ("#13;;;;;Box;#2", CalcValue::logical(true)), ("#13;;;;;Box;1", CalcValue::logical(true)), ("#13;;;;;Box;", CalcValue::logical(false)),
            ("#13;;;;;Box;~", none()), ("#21;;;;;LIST;#2", number(2.)), ("#15;;;;;LIST;", number(1.)), ("#15;;;;;LIST;#9", none()), ("#15;;;;;LIST;Fry", text("Fry")),
            ("#11;;;;;;|#12;;;;;One;|#12;;;;;Two;", number(1.)), ("#11;;;;;;~|#12;;;;;One;", none()), ("#5;;;;#5;x;", CalcValue::empty()), ("#99;;;;;Odd;", CalcValue::empty()),
            ("#213;;;;;dim;!T", CalcValue::logical(true)), ("#206;;;;;;dim", text("dim")), ("#6;;;;;;q|#22;;;;;LIST;#2", text("Broil")), ("#6;;;;;;q|#16;;;;;LIST;#3", text("3")),
        ] {
            assert_eq!(after(item, &[])[1], expected, "{item}");
        }
        assert_eq!(after("#6;;;;;;q|#22;;;;;LIST;#2", &[]), [number(3.), text("Broil"), none(), CalcValue::empty()]);
        for (kind, value, expected) in [
            (6, "", CalcValue::empty()), (7, "12", number(12.)), (7, " ", number(0.)), (8, "1.5", number(1.5)), (9, "12", text("=12")), (9, "a1", text("=\"a1\"")), (9, "=b1", text("=RC[1]")),
            (9, "=", text("=\"=\"")), (10, "b3", text("R3C2")), (10, "", text("")),
        ] {
            assert_eq!(after(&format!("#{kind};;;;;;"), &[&typed(1, value)])[1], expected, "{kind} {value}");
        }
        for wrong in ["#13;;;;;Box;x", "#7;;;;;;abc", "#8;;;;;;abc", "#15;;;;;R1C1:R3C1;#1", "#16;;;;;LIST;#2", "#22;;;;;LIST;#2", "#11;;;;;;#5|#12;;;;;One;", "#12;;;;;One;", "a;;;;;x;", ";;;;;x;", "#17;;;;;;#1", "#23;;;;;#1;", "#112;;;;;A;"] {
            assert!(dialog(wrong).is_err(), "{wrong}");
        }
        assert!(Dialog::new(&table(";;;#300;#200;Six"), list, &Fixed).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_wrong_entry_keeps_the_box_and_cancel_gives_false() {
        for (kind, value, says) in [(7, "a", "Integer"), (7, "40000", "Integer"), (7, "1.7", "Integer"), (8, " ", "Number"), (9, " ", "Formula"), (9, "=1+?", "Formula"), (10, "xxx", "Reference")] {
            let mut dialog = dialog(&format!("#{kind};;;;;;")).unwrap();
            assert_eq!(dialog.hear(&typed(1, value), &Fixed), DialogStep::Wait);
            let DialogStep::Show { form, message } = dialog.hear(r#"{"event":"pressed","id":"item2"}"#, &Fixed) else { panic!("{kind} {value}") };
            assert!(message.unwrap().starts_with(says) && form.contains(&format!("{value:?}")) && form.contains(r#""focus":"item1""#), "{form}");
            assert_eq!(dialog.hear(r#"{"event":"cancel"}"#, &Fixed), DialogStep::Close);
            assert_eq!(dialog.answer(), CalcValue::logical(false));
        }
        for (items, closes) in [("#2;;;;;No;", "FALSE"), ("#102;;;;;No;", "FALSE"), ("#3;;;;;Yes;", "1"), ("#103;;;;;Yes;", "1")] {
            let mut dialog = dialog(items).unwrap();
            assert_eq!(dialog.hear(r#"{"event":"pressed","id":"item1"}"#, &Fixed), DialogStep::Close);
            let answer = dialog.answer();
            assert_eq!(answer.as_array().map_or("FALSE".to_owned(), |own| words(own.iter_row_major().nth(6).unwrap())), closes, "{items}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_item_with_100_added_ends_the_dialog_at_once() {
        let yes = |id: usize| json!({ "event": "changed", "id": format!("item{id}"), "value": true }).to_string();
        let number = CalcValue::number;
        assert_eq!(after("#113;;;;;tick;!F", &[&yes(1)])[..2], [number(1.), CalcValue::logical(true)]);
        assert_eq!(after("#111;;;;;;#1|#12;;;;;A;|#12;;;;;B;", &[&yes(3)])[..2], [number(3.), number(2.)]);
        for kind in [115, 121] {
            let row = json!({ "event": "changed", "id": "item1", "value": [1] }).to_string();
            assert_eq!(after(&format!("#{kind};;;;;LIST;#1"), &[&row])[..2], [number(1.), number(2.)]);
        }
        let row = json!({ "event": "changed", "id": "item2", "value": [1] }).to_string();
        assert_eq!(after("#6;;;;;;|#16;;;;;LIST;", &[&row])[..2], [number(3.), text("Broil")]);
    }

    /// The dialog box of the Generic sample in Excel's SDK has texts in every cell, and no places inside its groups.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn items_without_a_place_stand_below_each_other_in_their_group() {
        let rows = ";;;494;210;Sample;|1;330;174;88;;OK;|14;305;15;154;73;&College;|11;;;;;;1|12;;;;;&One;1|12;;;;;R&&D;|6;19;29;251;;;|13;19;60;;;&Tick;0";
        let dialog = Dialog::new(&table(rows), list, &Fixed).unwrap();
        let form: Json = serde_json::from_str(&dialog.form()).unwrap();
        let controls = form["form"]["controls"].as_array().unwrap();
        let of = |id: &str| controls.iter().find(|own| own["id"] == id).unwrap();
        let place = |id: &str| of(id)["place"].as_array().unwrap().iter().map(|own| own.as_f64().unwrap()).collect::<Vec<_>>();
        let (group, one, two) = (place("item2"), place("item4"), place("item5"));
        assert!(one[0] > group[0] && one[1] > group[1] && one[0] == two[0] && two[1] >= one[1] + one[3], "{form}");
        assert!(two[1] + two[3] <= group[1] + group[3], "{form}");
        assert_eq!((&of("item4")["value"], &of("item4")["key"], &of("item5")["caption"], &of("item5")["group"]), (&json!(true), &json!("O"), &json!("R&D"), &json!("item3")));
        assert_eq!((&of("item1")["default"], controls.len()), (&json!(true), 6));
    }
}
