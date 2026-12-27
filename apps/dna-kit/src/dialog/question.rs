//! A short question as a form of CalcForms: a text, sometimes an icon, a field and a list, and its buttons.
//! The prompts of macros, the host's alerts and the question before a sheet is deleted are made of it.

use dna_forms::{Control, Event, Form, FormView, Handle, Kind, Place, Value};
use dna_skin_runtime::commands::KeyInput;
use leptos::prelude::*;

/// The controls of the field and of the list.
pub(super) const ENTRY: &str = "entry";
pub(super) const KINDS: &str = "kinds";
const ICON: &str = "icon";

// All in points.
const MARGIN: f64 = 10.;
const GAP: f64 = 6.;
const ICON_SIZE: f64 = 24.;

/// The sign beside a message, drawn in a square of 24.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Icon {
    pub(super) name: &'static str,
    /// What a screen reader says of it.
    pub(super) label: &'static str,
    /// Its colored shape, as SVG, and the mark on that.
    pub(super) ground: &'static str,
    pub(super) mark: &'static str,
}

impl Icon {
    fn picture(&self) -> std::sync::Arc<str> {
        let Self { ground, mark, .. } = self;
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 24 24">{ground}{mark}</svg>"#).into()
    }
}
/// The widest that a text is before it goes on in the next line.
const WIDEST: f64 = 320.;
const NARROWEST: f64 = 150.;
const BOX: f64 = 18.;
const BUTTON: f64 = 60.;
/// The line of a label that is as wide as its text must not break.
const SPARE: f64 = 4.;

type Marks = Vec<(String, String)>;

pub(super) fn marks<const N: usize>(pairs: [(&str, &str); N]) -> Marks {
    pairs.map(|(name, value)| (name.into(), value.into())).into()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Button {
    /// Its name in the form, which `Event::Pressed` brings.
    pub(super) id: String,
    pub(super) caption: String,
    pub(super) key: Option<char>,
    pub(super) off: bool,
    pub(super) marks: Marks,
}

/// A text field or a list, with its label. Without a label the question's own text names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Field {
    pub(super) label: &'static str,
    pub(super) value: Value,
    pub(super) rows: Vec<String>,
    pub(super) marks: Marks,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Question {
    pub(super) title: String,
    pub(super) icon: Option<Icon>,
    /// The question, then what else there is to say, each with the marks of its element.
    pub(super) texts: Vec<(String, Marks)>,
    pub(super) entry: Option<Field>,
    pub(super) kinds: Option<Field>,
    /// Below the fields: an error or a hint.
    pub(super) after: Vec<(String, Marks)>,
    pub(super) buttons: Vec<Button>,
    /// The button that Enter presses, from 0.
    pub(super) default: usize,
}

impl Question {
    /// The control that has the focus first.
    fn first(&self) -> Option<String> {
        if self.entry.is_some() {
            return Some(ENTRY.into());
        }
        self.buttons.get(self.default).map(|button| button.id.clone())
    }
}

/// The question's form. `size` gives the width and height of a text that is broken at a width.
pub(super) fn form(question: &Question, size: &dyn Fn(&str, f64) -> (f64, f64)) -> Form {
    let lines = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
    let measured = |texts: &[(String, Marks)]| -> Vec<(String, Marks, (f64, f64))> {
        texts.iter().map(|(text, marks)| {
            let text = lines(text);
            let size = size(&text, WIDEST);
            (text, marks.clone(), size)
        }).collect()
    };
    let (texts, after) = (measured(&question.texts), measured(&question.after));
    let indent = if question.icon.is_some() { ICON_SIZE + MARGIN } else { 0. };
    let widths: Vec<f64> = question.buttons.iter().map(|button| (size(&button.caption, WIDEST).0 + 2. * GAP).max(BUTTON)).collect();
    let row = widths.iter().sum::<f64>() + GAP * widths.len().saturating_sub(1) as f64;
    let wide = |texts: &[(String, Marks, (f64, f64))]| texts.iter().map(|(_, _, (width, _))| width.min(WIDEST) + SPARE).fold(0., f64::max);
    let fields = if question.entry.is_some() || question.kinds.is_some() { 220. } else { NARROWEST };
    let inside = (indent + wide(&texts)).max(wide(&after)).max(row).max(fields);
    let mut controls = Vec::new();
    let mut y = MARGIN;
    if let Some(icon) = &question.icon {
        let place = Place { x: MARGIN, y, w: ICON_SIZE, h: ICON_SIZE };
        let marks = [("data-prompt-icon", icon.name), ("role", "img"), ("aria-label", icon.label)];
        controls.push(Control {
            picture: Some(icon.picture()),
            marks: marks.map(|(name, value)| (name.into(), value.into())).to_vec(),
            ..Control::new(ICON, Kind::Label { wrap: false }, place)
        });
    }
    let say = |name: &str, texts: Vec<(String, Marks, (f64, f64))>, indent: f64, y: &mut f64, controls: &mut Vec<Control>| {
        for (at, (text, marks, (_, height))) in texts.into_iter().enumerate() {
            let place = Place { x: MARGIN + indent, y: *y, w: inside - indent, h: height + 2. };
            controls.push(Control { caption: text, marks, ..Control::new(format!("{name}{at}"), Kind::Label { wrap: true }, place) });
            *y += height + 2. + GAP;
        }
    };
    say("text", texts, indent, &mut y, &mut controls);
    if question.icon.is_some() {
        y = y.max(MARGIN + ICON_SIZE + GAP);
    }
    let text = Kind::Text { lines: false, secret: false, locked: false, most: 0 };
    for (id, kind, field) in [(ENTRY, text, &question.entry), (KINDS, Kind::Drop, &question.kinds)] {
        let Some(field) = field else { continue };
        let label = if field.label.is_empty() { 0. } else { 52. };
        let mut marks = field.marks.clone();
        if label > 0. {
            let place = Place { x: MARGIN, y: y + 3., w: label, h: BOX - 3. };
            controls.push(Control { caption: field.label.into(), ..Control::new(format!("{id}:label"), Kind::Label { wrap: false }, place) });
            marks.push(("aria-label".into(), field.label.into()));
        }
        let mut control = Control::new(id, kind, Place { x: MARGIN + label, y, w: inside - label, h: BOX });
        control.value = field.value.clone();
        control.items = field.rows.iter().map(|row| vec![row.clone()]).collect();
        control.names = (0..field.rows.len()).map(|at| at.to_string()).collect();
        control.marks = marks;
        controls.push(control);
        y += BOX + GAP;
    }
    say("after", after, 0., &mut y, &mut controls);
    y += GAP;
    let mut x = MARGIN + inside - row;
    for (at, (button, width)) in question.buttons.iter().zip(widths).enumerate() {
        let place = Place { x, y, w: width, h: BOX };
        let mut control = Control::new(button.id.clone(), Kind::Button { default: at == question.default }, place);
        control.caption = button.caption.clone();
        control.key = button.key;
        control.enabled = !button.off;
        control.marks = button.marks.clone();
        controls.push(control);
        x += width + GAP;
    }
    Form { title: question.title.clone(), width: inside + 2. * MARGIN, height: y + BOX + MARGIN, controls }
}

/// Shows the question. Enter presses the default button, `on_key` hears the other keys without Ctrl first.
pub(super) fn view(
    question: Signal<Question>,
    handle: Handle,
    on_event: Callback<Event>,
    on_key: impl Fn(&KeyInput) -> bool + Send + Sync + 'static,
) -> impl IntoView {
    let broken = RwSignal::new(None::<String>);
    super::canvas::warm_after(std::time::Duration::from_millis(20), move |reason| {
        let _ = broken.try_set(Some(reason));
    });
    let form = Memo::new(move |_| {
        if !dna_forms::ready() {
            return Form::default();
        }
        question.with(|question| form(question, &|text, widest| dna_forms::text_size(text, false, Some(widest))))
    });
    let shown = Memo::new(move |_| form.with(|form| !form.controls.is_empty()));
    Effect::new(move |_| {
        if shown.get()
            && let Some(first) = question.with_untracked(Question::first)
        {
            handle.focus(&first);
        }
    });
    let on_key = Callback::new(move |(input, control): (KeyInput, Option<String>)| {
        if input.ctrl || input.meta || input.composing {
            return false;
        }
        if input.key != "Enter" {
            return on_key(&input);
        }
        // Enter on another button presses that one.
        let press = question.with_untracked(|question| {
            let focused = question.buttons.iter().find(|button| Some(&button.id) == control.as_ref());
            focused.or(question.buttons.get(question.default)).filter(|button| !button.off).map(|button| button.id.clone())
        });
        if let Some(id) = press {
            on_event.run(Event::Pressed { id });
        }
        true
    });
    let points = |of: fn(&Form) -> f64| move || shown.get().then(|| form.with(|form| format!("{}pt", of(form))));
    view! {
        <div class="dna-dialog-form" style:width=points(|form| form.width) style:height=points(|form| form.height)>
            <Show when=move || shown.get()>
                <FormView form=form handle=handle on_event=on_event on_key=on_key/>
            </Show>
            {move || broken.get().map(|text| view! { <p class="dna-dialog-message" role="alert">{text}</p> })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters of 5 points, lines of 11.
    fn size(text: &str, widest: f64) -> (f64, f64) {
        let lines = text.split('\n').map(|line| (line.len() as f64 * 5. / widest).ceil().max(1.)).sum::<f64>();
        let longest = text.split('\n').map(str::len).max().unwrap_or_default() as f64 * 5.;
        (longest.min(widest), lines * 11.)
    }

    fn button(id: &str) -> Button {
        Button { id: id.into(), caption: id.into(), ..Button::default() }
    }

    /// Native-only: measures with Windows' letters in place of the page's.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_question_shows_its_letters_whole() {
        dna_forms::measure_as_windows().unwrap();
        let size = |text: &str, widest: f64| dna_forms::text_size(text, false, Some(widest));
        let field = |label| Field { label, value: Value::Text("Quarterly, page (g)".into()), ..Field::default() };
        let text = |text: &str| (text.to_owned(), Vec::new());
        let question = Question {
            icon: Some(Icon { name: "question", label: "Question", ground: "", mark: "" }),
            texts: vec![text("Do you want to keep it, or empty the copy?\nYou may (again)"), text("One line, by itself, gjpqy.")],
            entry: Some(field("Copy, by:")),
            kinds: Some(Field { rows: vec!["Any type (*.*)".into()], value: Value::Rows(vec![0]), ..field("Type:") }),
            after: vec![text("Type a name, please."), text(&"Every page, again. ".repeat(30))],
            buttons: vec![button("Yes, copy"), button("Try again (slowly)")],
            ..Question::default()
        };
        assert_eq!(dna_forms::cut_text(&form(&question, &size)).unwrap(), [""; 0]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn everything_in_a_question_has_its_own_room() {
        let long = "word ".repeat(100);
        for icon in [None, Some(Icon { name: "question", label: "Question", ground: "", mark: "" })] {
            for entry in [None, Some(Field { label: "File name", ..Field::default() })] {
                let question = Question {
                    icon: icon.clone(),
                    texts: vec![("Keep it?\r\nYes or no".into(), Vec::new()), (long.clone(), Vec::new())],
                    kinds: entry.clone(),
                    entry,
                    after: vec![("Type a name.".into(), Vec::new())],
                    buttons: vec![button("Yes"), button("No"), button("A button with a long caption")],
                    default: 1,
                    ..Question::default()
                };
                let form = form(&question, &size);
                for (at, one) in form.controls.iter().enumerate() {
                    let Place { x, y, w, h } = one.place;
                    assert!(x >= MARGIN && y >= MARGIN && x + w <= form.width - MARGIN + 0.01 && y + h <= form.height - MARGIN + 0.01, "{one:?}");
                    for other in &form.controls[at + 1..] {
                        let b = other.place;
                        assert!(x + w <= b.x || b.x + b.w <= x || y + h <= b.y || b.y + b.h <= y, "{} and {}", one.id, other.id);
                    }
                }
                let text = form.controls.iter().find(|control| control.id == "text0").unwrap();
                assert_eq!(text.caption, "Keep it?\nYes or no");
                let heavy: Vec<_> = form.controls.iter().filter(|control| control.kind == Kind::Button { default: true }).map(|control| control.id.as_str()).collect();
                assert_eq!(heavy, ["No"]);
                assert_eq!(question.first().as_deref(), Some(if question.entry.is_some() { ENTRY } else { "No" }));
            }
        }
    }
}
