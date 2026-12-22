//! The form as a window draws it, and the person's input, as JSON.
//!
//! Every presenter (the browser page, a Windows window) renders the same model and sends the
//! same input, so layout, colour and behaviour are decided here, once. Lengths are CSS pixels at
//! 96 DPI (a point is 4/3 px).
//!
//! Model: `{"form":id,"caption":..,"modal":bool,"width":px,"height":px,"back":css,"fore":css,
//! "font":{..},"controls":[control..],"focus":name|null}`; a control is `{"name","kind","parent",
//! "left","top","width","height","caption","text","check","list":[[..]],"index","selected",
//! "visible","enabled","locked","back","fore","transparent","font","tab","tabStop","default",
//! "cancel","accelerator","multiLine","wordWrap","password","align","effect","border",
//! "multiSelect","dropList","columns","tip"}`. State is the same object.
//!
//! The model that opens a window also has `startUp`, the form's StartUpPosition: 1 centred on the
//! application, 2 centred on the screen, 0 and 3 at `left` and `top` (null: 0).
//!
//! The model's `focusSerial` counts the runtime's focus decisions: a window moves its focus to
//! `focus` when the serial changed (code's SetFocus, a handler that cancelled Exit).
//!
//! Input: `{"event":"click"|"dblclick"|"change"|"select"|"selected"|"focus"|"key"|"close","control":name,
//! "value":text,"index":n,"on":bool,"key":"Enter"|"Escape"|letter,"alt":bool,"focus":name}`.

use super::{Form, controls::Control, design::css_color, design::FontDesign};
use serde_json::{Value, json};

fn px(points: f32) -> f64 {
    (points as f64 * 4.0 / 3.0 * 100.0).round() / 100.0
}

fn font(font: &FontDesign) -> Value {
    json!({
        "name": font.name,
        "size": px(font.size),
        "bold": font.bold,
        "italic": font.italic,
        "underline": font.underline,
        "strike": font.strikeout,
    })
}

fn control(control: &Control) -> Value {
    let state = control.state.borrow();
    let list = control.list.borrow();
    let parent = state.parent.and_then(|parent| {
        control
            .form
            .upgrade()
            .and_then(|form| form.controls().get(parent).map(|parent| parent.name()))
    });
    let pages: Vec<Value> = state
        .pages
        .iter()
        .map(|page| {
            json!({
                "name": page.name,
                "caption": page.caption,
                "tip": page.tip,
                "accelerator": page.accelerator.map(String::from),
            })
        })
        .collect();
    json!({
        "name": state.name,
        "kind": state.kind.class(),
        "parent": parent,
        "left": px(state.left),
        "top": px(state.top),
        "width": px(state.width),
        "height": px(state.height),
        "caption": state.caption,
        "text": state.value,
        "check": control.check.get().map_or(Value::Null, Value::Bool),
        "number": control.number.get(),
        "min": state.min,
        "max": state.max,
        "list": list.rows,
        "index": list.index,
        "selected": list.selected,
        "visible": state.visible,
        "enabled": state.enabled,
        "locked": state.locked,
        "back": css_color(state.back_color),
        "fore": css_color(state.fore_color),
        "transparent": !state.back_style_opaque,
        "font": font(&state.font),
        "tab": state.tab_index,
        "tabStop": state.tab_stop,
        "default": state.default,
        "cancel": state.cancel,
        "accelerator": state.accelerator.map(String::from),
        "multiLine": state.multi_line,
        "wordWrap": state.word_wrap,
        "password": state.password_char.map(String::from),
        "align": match state.text_align { 2 => "center", 3 => "right", _ => "left" },
        "effect": state.special_effect,
        "border": state.border_style,
        "multiSelect": state.multi_select,
        "dropList": state.drop_list,
        "columns": state.column_count,
        "tip": state.tip,
        "orientation": state.orientation,
        "pages": pages,
        "page": state.page,
    })
}

fn body(form: &Form) -> Value {
    let design = form.design.clone().unwrap_or_default();
    let [left, top, width, height] = form.geometry.get();
    // Without an explicit size the window wraps the saved client area.
    let inside_width = width.map_or(design.inside_width, |width| width - 12.0);
    json!({
        "form": form.id,
        "name": form.name,
        "caption": form.caption.borrow().clone(),
        "left": left.map(px),
        "top": top.map(px),
        "width": px(inside_width),
        "height": px(height.map_or(design.inside_height, |height| (height - 30.0).max(0.0))),
        "back": css_color(design.back_color),
        "fore": css_color(design.fore_color),
        "font": font(&design.font),
        "controls": form.controls().iter().map(|c| control(c)).collect::<Vec<_>>(),
        "focus": form.focus.borrow().clone(),
        "focusSerial": form.focus_serial.get(),
    })
}

/// The whole form, for the window that opens it.
pub(crate) fn model(form: &Form, modal: bool) -> String {
    let mut model = body(form);
    model["modal"] = Value::Bool(modal);
    model["startUp"] = Value::from(form.start_up_position.get());
    model.to_string()
}

/// The form's current state, after VBA changed it.
pub(crate) fn state(form: &Form) -> String {
    body(form).to_string()
}

/// One input from the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Input {
    pub event: String,
    pub control: Option<String>,
    pub value: Option<String>,
    pub index: Option<i32>,
    pub on: Option<bool>,
    pub key: Option<String>,
    pub alt: bool,
    pub focus: Option<String>,
}

impl Input {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(text).map_err(|error| format!("UserForm input: {error}"))?;
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(Self {
            event: text("event").ok_or("UserForm input without an event")?,
            control: text("control"),
            value: text("value"),
            index: value.get("index").and_then(Value::as_i64).map(|index| index as i32),
            on: value.get("on").and_then(Value::as_bool),
            key: text("key"),
            alt: value.get("alt").and_then(Value::as_bool).unwrap_or(false),
            focus: text("focus"),
        })
    }

    pub(crate) fn to_json(&self) -> String {
        json!({
            "event": self.event,
            "control": self.control,
            "value": self.value,
            "index": self.index,
            "on": self.on,
            "key": self.key,
            "alt": self.alt,
            "focus": self.focus,
        })
        .to_string()
    }
}
