//! `DIALOG.BOX`: a dialog box that a table of items describes, as Excel 4 had them and the C API still has (dc-yovfx).
//!
//! The table has a row for each item and a first one for the box itself: the kind of item, its place, its size, its text
//! and what it begins with. The answer is the table with what the person chose, or FALSE. The program shows the box with
//! DNA Calc's own forms: this makes the form as JSON (`apps/dna-forms/src/wire.rs`) and hears what the person did in it.
//! What each kind begins with and gives back are the answers of Excel 16.0.20729 of 26 and 27 Dec 2026. [`layout`] has the
//! places.

mod folders;
mod layout;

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

/// How a program shows a dialog box.
#[derive(Clone)]
pub struct DialogScreen {
    pub show: ShowDialog,
    /// The person at the box may see the files of the computer that the program runs on. Lists of files are empty otherwise.
    pub files: bool,
}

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
    /// A question mark, an `i` or an exclamation mark.
    Icon(usize),
    /// The files of the current folder that fit the pattern in the edit box before it, and the folders in it.
    Files,
    Folders,
    /// The current folder, as it was when the box opened.
    Folder,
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
    /// The caption, or the pattern of a list of files.
    text: String,
    rows: Vec<String>,
    /// What a box has in it now.
    typed: String,
    /// The chosen row or option, from 0.
    chosen: Option<usize>,
    /// The chosen rows of a list that takes several, whose table names them.
    many: Option<Vec<usize>>,
    checked: bool,
    /// The person changed it, so that the table gets a new value.
    changed: bool,
}

pub(crate) struct Dialog {
    table: Vec<Vec<CalcValue>>,
    items: Vec<Item>,
    title: String,
    size: [Option<f64>; 2],
    /// The item that has the keys first. Without one it is the default button.
    first: Option<usize>,
    /// The folder that the lists of files show.
    folder: Option<std::path::PathBuf>,
    answer: Option<CalcValue>,
}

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

/// A caption without the marks of its access key, and that key with its place in the caption.
fn caption(text: &str) -> (String, Option<(char, usize)>) {
    let (mut shown, mut key, mut letters) = (String::new(), None, text.chars());
    while let Some(letter) = letters.next() {
        match letter {
            '&' => {
                let Some(next) = letters.next() else { break };
                key = key.or(Some((next, shown.chars().count())).filter(|(next, _)| *next != '&'));
                shown.push(next);
            }
            '\r' | '\n' => shown.push(' '),
            letter => shown.push(letter),
        }
    }
    (shown, key)
}

/// The signs of item 17: a question, information and a warning. They fill their place, as in Excel.
const ICONS: [&str; 3] = [
    concat!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" preserveAspectRatio="none"><circle cx="16" cy="16" r="15" fill="#1d5fbf"/>"##,
        r##"<path d="M11 12.5a5 5 0 1 1 7.6 4.3c-1.7 1-2.6 1.9-2.6 3.7" fill="none" stroke="#fff" stroke-width="3"/><circle cx="16" cy="24.8" r="1.9" fill="#fff"/></svg>"##
    ),
    concat!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" preserveAspectRatio="none"><circle cx="16" cy="16" r="15" fill="#1d5fbf"/>"##,
        r##"<circle cx="16" cy="8.5" r="2.1" fill="#fff"/><path d="M12.5 14h4.8v10M12 24.5h8.5" fill="none" stroke="#fff" stroke-width="3"/></svg>"##
    ),
    concat!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" preserveAspectRatio="none"><path d="M16 3 30.5 29h-29z" fill="#ffd11a" stroke="#a87b00" stroke-linejoin="round"/>"##,
        r##"<path d="M16 11.5v9.5" stroke="#222" stroke-width="3"/><circle cx="16" cy="24.8" r="1.8" fill="#222"/></svg>"##
    ),
];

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
            18 => Self::Files,
            19 => Self::Folders,
            20 => Self::Folder,
            24 => Self::Help,
            17 | 23 => return None,
            _ => Self::Nothing,
        })
    }
}

impl Dialog {
    /// `list` gives the values of a name. An error says why Excel, or DNA Calc, does not show the box.
    /// `files`: the lists of files show what the computer has.
    pub(crate) fn new(table: &CalcArray, list: impl Fn(&str) -> Option<CalcValue>, notation: &dyn Notation, files: bool) -> Result<Self, String> {
        if table.shape().cols != 7 {
            return Err("the table of a dialog box has 7 columns".into());
        }
        let cells: Vec<_> = table.iter_row_major().cloned().collect();
        let table: Vec<Vec<CalcValue>> = cells.chunks(7).map(<[_]>::to_vec).collect();
        let folder = files.then(folders::current).flatten();
        let mut items: Vec<Item> = Vec::new();
        for (at, row) in table.iter().enumerate().skip(1) {
            let wrong = |what: &str| Err(format!("item {at} of the dialog box {what}"));
            let Some(code) = number(&row[0]).filter(|code| *code >= 0.) else { return wrong("has no number for its kind") };
            let known = matches!(code as i32, 1..=24 | 101..=124 | 201..=224);
            let kind = match Kind::of(if known { code % 100. } else { 99. }) {
                Some(kind) => kind,
                None if code % 100. == 17. => match given(&row[5]).and_then(number).filter(|own| (1. ..4.).contains(own)) {
                    Some(own) => Kind::Icon(own as usize - 1),
                    None => return wrong("is an icon that is none of 1, 2 and 3"),
                },
                // Excel 16.0.20729 refused each picture, shape and chart of the sheet that it was asked for.
                None => return wrong("is a picture button, which Excel doesn't show either"),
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
                many: None,
                checked: false,
                changed: false,
            };
            match kind {
                Kind::Edit(edit) => {
                    let begins = start.filter(|_| !broken).map(words).unwrap_or_default();
                    if matches!(edit, Edit::Integer | Edit::Number) && !begins.is_empty() && begins.trim().parse::<f64>().is_err() {
                        return wrong("begins with a text that is no number");
                    }
                    let unread = || format!("item {at} of the dialog box begins with {begins}, which can't be read");
                    item.typed = match edit {
                        Edit::Formula if begins.starts_with('=') => notation.to_a1(&begins).ok_or_else(unread)?,
                        // The table has its addresses in R1C1 notation, where `C3` is a column. One that is no address
                        // there can be one in A1.
                        Edit::Reference if !begins.is_empty() => match notation.to_a1(&begins) {
                            Some(read) if calc_xll_values::is_address(&read) || !calc_xll_values::is_address(&begins) => read,
                            _ if calc_xll_values::is_address(&begins) => begins,
                            _ => return Err(unread()),
                        },
                        _ => begins,
                    };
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
                Kind::List { linked, drops } => {
                    let Some(rows) = list(&item.text) else { return wrong("is a list of a name that the add-in has not set") };
                    item.rows = rows.as_array().map_or_else(|| vec![words(&rows)], |rows| rows.iter_row_major().map(words).collect());
                    item.chosen = match start {
                        None => Some(0),
                        Some(own) => number(own).filter(|own| *own >= 1.).map(|own| own as usize - 1),
                    }
                    .filter(|own| *own < item.rows.len());
                    if start.is_some_and(|own| number(own).is_none() && own.as_error().is_none()) {
                        if linked || drops {
                            return wrong("has a name for several choices, which only a list that stays open can take");
                        }
                        // The rows that the name has are chosen at first. Excel 16.0.20729 means that too, and often chose others.
                        let rows = list(&words(start.expect("it was just seen")));
                        let rows = rows.iter().flat_map(|own| own.as_array().map_or_else(|| vec![own.clone()], |own| own.iter_row_major().cloned().collect()));
                        item.many = Some(rows.filter_map(|own| own.as_number()).filter(|own| (1. ..=item.rows.len() as f64).contains(own)).map(|own| own as usize - 1).collect());
                    }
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
                Kind::Files | Kind::Folders => {
                    let edit = items.iter().rposition(|own| own.kind != Kind::Files).filter(|own| items[*own].kind == Kind::Edit(Edit::Text));
                    let Some(edit) = edit else { return wrong("is a list of files, and no edit box for their names stands before it") };
                    if items[edit].typed.is_empty() {
                        items[edit].typed = "*.*".into();
                    }
                    item.text = items[edit].typed.clone();
                    if let Some(folder) = &folder {
                        item.rows = if kind == Kind::Files { folders::files(folder, &item.text) } else { folders::folders(folder) };
                    }
                }
                Kind::Folder => item.text = folder.as_ref().map(|own| own.to_string_lossy().into_owned()).unwrap_or_default(),
                // It is there for the current folder, and Excel 16.0.20729 leaves it empty.
                Kind::Label if items.last().is_some_and(|own| own.kind == Kind::Folders) => item.text.clear(),
                _ => {}
            }
            // A list of files stands before one of folders.
            if items.last().is_some_and(|own| own.kind == Kind::Files) && kind != Kind::Folders {
                return wrong("stands where a list of folders has to");
            }
            items.push(item);
        }
        if items.last().is_some_and(|own| own.kind == Kind::Files) {
            return Err("a list of files of the dialog box has no list of folders after it".into());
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
            folder,
            table,
            answer: None,
        })
    }

    pub(crate) fn answer(self) -> CalcValue {
        self.answer.unwrap_or_else(|| CalcValue::logical(false))
    }

    /// The names that the lists with several choices give a value, once the person has closed the box with OK: the numbers
    /// of the chosen rows beside each other.
    pub(crate) fn choices(&self) -> Vec<(String, CalcValue)> {
        let lists = self.items.iter().zip(self.table.iter().skip(1)).filter(|_| self.answer.is_some());
        lists.filter_map(|(item, row)| {
            let chosen = item.many.as_ref()?.iter().map(|own| CalcValue::number(*own as f64 + 1.)).collect::<Vec<_>>();
            Some((words(&row[6]), if chosen.is_empty() { None } else { CalcArray::from_rows(vec![chosen]) }.map_or(CalcValue::error(WorksheetErrorCode::NA), CalcValue::array)))
        }).collect()
    }

    /// The group of options that an option belongs to, and which one of them it is.
    fn owner(&self, option: usize) -> (usize, usize) {
        let owner = self.items[..option].iter().rposition(|own| own.kind == Kind::Options).expect("it was seen when the table was read");
        (owner, option - owner - 1)
    }

    /// The button that Enter presses.
    fn default(&self) -> Option<usize> {
        self.items.iter().position(|own| own.enabled && matches!(own.kind, Kind::Button { default: true, .. }))
    }

    /// The control that takes the keys for an item.
    fn focus(&self, at: usize) -> Option<usize> {
        match self.items[at].kind {
            Kind::Options => self.items[at].chosen.map(|chosen| at + 1 + chosen),
            Kind::Label | Kind::Group | Kind::Nothing | Kind::Icon(_) | Kind::Folder => None,
            Kind::List { linked: true, drops: true } => Some(at - 1),
            _ => Some(at),
        }
    }

    /// The form as it is now. `focus` beside it names the control that gets the keys.
    pub(crate) fn form(&self) -> String {
        let (places, size) = self.layout();
        let points = |pixels: &[i32]| pixels.iter().map(|own| f64::from(*own) * 0.75).collect::<Vec<_>>();
        let default = self.default();
        let mut controls = Vec::new();
        for (at, item) in self.items.iter().enumerate() {
            let Some(place) = &places[at] else { continue };
            let (words, key) = caption(&item.text);
            let mut control = json!({ "id": format!("item{}", at + 1), "place": points(place), "enabled": item.enabled });
            let mut set = |parts: Json| control.as_object_mut().expect("it is an object").extend(parts.as_object().expect("so is this").clone());
            let captioned = match key {
                Some((key, at)) => json!({ "caption": words, "key": key.to_string(), "underlined": at }),
                None => json!({ "caption": words }),
            };
            match item.kind {
                Kind::Button { .. } | Kind::Help => {
                    set(json!({ "kind": "button", "default": default == Some(at) }));
                    set(captioned);
                }
                Kind::Label => {
                    set(json!({ "kind": "label", "wrap": item.place[2..].iter().any(Option::is_some) }));
                    set(captioned);
                }
                // The edit box of a drop-down list is one control with it.
                Kind::Edit(_) => match self.items.get(at + 1).filter(|next| next.kind == Kind::List { linked: true, drops: true }) {
                    Some(list) => set(json!({ "kind": "combo", "value": item.typed, "items": list.rows })),
                    None => {
                        set(json!({ "kind": "text", "value": item.typed }));
                        // These two point at cells, as in Excel. A box of several lines has no room for that.
                        set(match item.kind {
                            _ if place[3] > 22 => json!({ "lines": true }),
                            Kind::Edit(Edit::Reference) => json!({ "picks": "reference" }),
                            Kind::Edit(Edit::Formula) => json!({ "picks": "formula" }),
                            _ => json!({}),
                        });
                    }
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
                // The text of a group of options is that of a frame around them.
                Kind::Group | Kind::Options => set(json!({ "kind": "group", "caption": words })),
                Kind::Icon(own) => {
                    let sized = format!("<svg width=\"{}\" height=\"{}\"", place[2], place[3]);
                    set(json!({ "kind": "label", "picture": ICONS[own].replacen("<svg", &sized, 1) }));
                }
                Kind::Folder => set(json!({ "kind": "label", "caption": item.text })),
                Kind::List { linked: true, drops: true } | Kind::Nothing => continue,
                Kind::Files | Kind::Folders => set(json!({ "kind": "list", "items": item.rows, "value": item.chosen })),
                Kind::List { .. } if item.many.is_some() => set(json!({ "kind": "list", "items": item.rows, "value": item.many, "choose": "extended" })),
                Kind::List { drops, .. } => set(json!({ "kind": if drops { "drop" } else { "list" }, "items": item.rows, "value": item.chosen })),
            }
            controls.push(control);
        }
        let first = self.first.and_then(|own| self.focus(own)).or(default).map(|own| format!("item{}", own + 1));
        json!({ "form": { "title": self.title, "width": f64::from(size[0]) * 0.75, "height": f64::from(size[1]) * 0.75, "font": layout::FONT.0, "size": layout::FONT.1, "close": true, "controls": controls }, "focus": first }).to_string()
    }

    /// The person did something in the form.
    pub(crate) fn hear(&mut self, event: &str, notation: &dyn Notation) -> DialogStep {
        let event: Json = serde_json::from_str(event).unwrap_or_default();
        let at = event["id"].as_str().and_then(|id| id.strip_prefix("item")?.parse::<usize>().ok()).and_then(|at| at.checked_sub(1)).filter(|at| *at < self.items.len());
        match (event["event"].as_str(), at) {
            (Some("cancel" | "closing"), _) => DialogStep::Close,
            // Without a default button Enter closes the box as the item with the keys.
            (Some("accept"), focused) => match self.default().or(focused) {
                Some(at) if matches!(self.items[at].kind, Kind::Button { .. }) => self.press(at, notation),
                Some(at) => self.finish(at, notation),
                None => DialogStep::Wait,
            },
            (Some("pressed"), Some(at)) => self.press(at, notation),
            (Some("changed"), Some(at)) => self.change(at, &event["value"], notation),
            (Some("opened"), Some(at)) => self.open(at, &event["row"], notation),
            _ => DialogStep::Wait,
        }
    }

    /// A double click on a row: go to that folder, or choose it and press the default button.
    fn open(&mut self, at: usize, row: &Json, notation: &dyn Notation) -> DialogStep {
        match self.items[at].kind {
            Kind::List { drops: false, .. } | Kind::Files => self.default().map_or(DialogStep::Wait, |at| self.press(at, notation)),
            Kind::Folders => {
                let row = row.as_u64().and_then(|row| self.items[at].rows.get(row as usize));
                let Some(folder) = self.folder.as_ref().zip(row).and_then(|(folder, row)| folders::enter(folder, row)) else {
                    return DialogStep::Wait;
                };
                (self.items[at].rows, self.items[at].chosen) = (folders::folders(&folder), None);
                if self.items[at - 1].kind == Kind::Files {
                    (self.items[at - 1].rows, self.items[at - 1].chosen) = (folders::files(&folder, &self.items[at - 1].text), None);
                }
                let edit = self.items[..at].iter().rposition(|own| matches!(own.kind, Kind::Edit(_)));
                (self.folder, self.first) = (Some(folder), edit);
                if self.items[at].trigger {
                    return self.finish(at, notation);
                }
                DialogStep::Show { form: self.form(), message: None }
            }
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
            Kind::List { .. } if item.many.is_some() => item.many = Some(value.as_array().into_iter().flatten().filter_map(Json::as_u64).map(|row| row as usize).collect()),
            Kind::Files => {
                item.chosen = row.filter(|row| *row < item.rows.len());
                if let Some(chosen) = item.chosen.map(|row| item.rows[row].clone()) {
                    (self.items[at - 1].typed, self.items[at - 1].changed) = (chosen, true);
                    self.first = Some(at);
                    return DialogStep::Show { form: self.form(), message: None };
                }
            }
            Kind::Folders => {
                item.chosen = row.filter(|row| *row < item.rows.len());
                return DialogStep::Wait;
            }
            Kind::List { linked, .. } => {
                item.chosen = row.filter(|row| *row < item.rows.len());
                let chosen = item.chosen.map(|row| item.rows[row].clone());
                if let Some(chosen) = chosen.filter(|_| linked) {
                    (self.items[at - 1].typed, self.items[at - 1].changed) = (chosen, true);
                    self.first = Some(at);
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
        Kind::List { .. } if item.many.is_some() => return Ok(None),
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
    pub(super) struct Fixed;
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
    pub(super) fn cell(own: &str) -> CalcValue {
        match (own.get(..1), own) {
            (Some("#"), own) => CalcValue::number(own[1..].parse().unwrap()),
            (Some("!"), own) => CalcValue::logical(own == "!T"),
            (Some("~"), _) => CalcValue::error(WorksheetErrorCode::NA),
            (_, "") => CalcValue::empty(),
            (_, own) => text(own),
        }
    }

    fn table(rows: &str) -> CalcArray {
        CalcArray::from_rows(rows.split('|').map(|row| row.split(';').map(cell).collect()).collect()).unwrap()
    }

    pub(super) fn list(name: &str) -> Option<CalcValue> {
        matches!(name, "LIST" | "WAYS" | "LONGLIST" | "MIXED" | "{1,2,3,\"A\",\"B\"}" | "{1;2;3;\"A\";\"B\"}" | "={\"A\",\"B\"}").then(|| CalcValue::array(table("Bake|Broil|#3")))
    }

    fn dialog(items: &str) -> Result<Dialog, String> {
        Dialog::new(&table(&format!(";;;#300;#200;Test;|{items}|#1;#200;#10;#70;;OK;")), list, &Fixed, false)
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
        for wrong in ["#13;;;;;Box;x", "#7;;;;;;abc", "#8;;;;;;abc", "#15;;;;;R1C1:R3C1;#1", "#16;;;;;LIST;#2", "#22;;;;;LIST;#2", "#11;;;;;;#5|#12;;;;;One;", "#12;;;;;One;", "a;;;;;x;", ";;;;;x;", "#17;;;;;;#1", "#17;;;;;#4;", "#17;;;;;x;", "#23;;;;;Picture 1;", "#112;;;;;A;", "#18;;;;;;", "#6;;;;;;|#18;;;;;;", "#7;;;;;;|#18;;;;;;|#19;;;;;;", "#6;;;;;;|#16;;;;;LIST;Fry", "#21;;;;;LIST;Fry"] {
            assert!(dialog(wrong).is_err(), "{wrong}");
        }
        assert!(Dialog::new(&table(";;;#300;#200;Six"), list, &Fixed, false).is_err());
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

    /// A box may have texts in every cell, and no places inside its groups.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn items_without_a_place_stand_below_each_other_in_their_group() {
        let rows = ";;;420;240;Sample;|1;300;200;80;;OK;|14;250;20;150;80;&Kind;|11;;;;;;1|12;;;;;&One;1|12;;;;;R&&D;|6;20;30;200;;;|13;20;70;;;&Tick;0";
        let dialog = Dialog::new(&table(rows), list, &Fixed, false).unwrap();
        let form: Json = serde_json::from_str(&dialog.form()).unwrap();
        let controls = form["form"]["controls"].as_array().unwrap();
        let of = |id: &str| controls.iter().find(|own| own["id"] == id).unwrap();
        let place = |id: &str| of(id)["place"].as_array().unwrap().iter().map(|own| own.as_f64().unwrap()).collect::<Vec<_>>();
        let (group, one, two) = (place("item2"), place("item4"), place("item5"));
        assert!(one[0] > group[0] && one[1] > group[1] && one[0] == two[0] && two[1] == one[1] + 13.5, "{form}");
        assert!(two[1] + two[3] <= group[1] + group[3], "{form}");
        assert_eq!((&of("item4")["value"], &of("item4")["key"], &of("item5")["caption"], &of("item5")["group"]), (&json!(true), &json!("O"), &json!("R&D"), &json!("item3")));
        assert_eq!((&of("item1")["default"], controls.len()), (&json!(true), 6));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_list_with_several_choices_gives_them_to_a_name() {
        for (chosen, expected) in [(json!([1, 2]), Some(vec![2., 3.])), (json!([]), None)] {
            let mut dialog = dialog("#15;;;;;LIST;Picks").unwrap();
            assert!(dialog.form().contains(r#""choose":"extended""#));
            assert_eq!(dialog.items[0].many, Some(Vec::new()));
            assert_eq!(dialog.hear(&json!({ "event": "changed", "id": "item1", "value": chosen }).to_string(), &Fixed), DialogStep::Wait);
            assert_eq!(dialog.choices(), []);
            assert_eq!(dialog.hear(r#"{"event":"accept"}"#, &Fixed), DialogStep::Close);
            let rows = expected.map(|own| vec![own.into_iter().map(CalcValue::number).collect()]);
            let value = rows.map_or(CalcValue::error(WorksheetErrorCode::NA), |rows| CalcValue::array(CalcArray::from_rows(rows).unwrap()));
            assert_eq!(dialog.choices(), [("Picks".to_owned(), value)]);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn enter_and_a_double_click_press_the_default_button() {
        let opened = r#"{"event":"opened","id":"item1","row":1}"#;
        let row = r#"{"event":"changed","id":"item1","value":[1]}"#;
        assert_eq!(after("#15;;;;;LIST;", &[row, opened])[..2], [CalcValue::number(2.), CalcValue::number(2.)]);
        // Without one Enter closes the box with the number of the item that has the keys.
        let mut dialog = Dialog::new(&table(";;;#300;#200;Test;|#6;;;;;;|#3;;;;;Go;"), list, &Fixed, false).unwrap();
        assert_eq!(dialog.hear(r#"{"event":"accept","id":"item1"}"#, &Fixed), DialogStep::Close);
        assert_eq!(dialog.answer().as_array().unwrap().iter_row_major().nth(6), Some(&CalcValue::number(1.)));
    }

    /// Native-only: a page has no folders.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_list_of_files_gives_the_name_to_its_edit_box() {
        let items = "#6;;;;;;*.toml|#18;;;;;;|#19;;;;;;|#5;;;;;here;|#20;;;;;;";
        let own = Dialog::new(&table(&format!(";;;#300;#400;Test;|{items}")), list, &Fixed, true).unwrap();
        // The tests of a crate run in its folder.
        assert_eq!((&own.items[1].rows[..], own.items[3].text.as_str()), (&["Cargo.toml".to_owned()][..], ""));
        assert!(own.items[2].rows.contains(&"[src]".to_owned()) && own.items[4].text.contains("calc-host"));
        let mut own = own;
        let step = own.hear(r#"{"event":"changed","id":"item2","value":[0]}"#, &Fixed);
        assert!(matches!(step, DialogStep::Show { form, .. } if form.contains(r#""value":"Cargo.toml""#)));
        // Where the person may not see the computer's files, the lists are empty.
        let closed = dialog(items).unwrap();
        assert!(closed.items[1].rows.is_empty() && closed.items[2].rows.is_empty() && closed.items[4].text.is_empty());
    }
}
