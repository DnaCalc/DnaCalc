use leptos::prelude::*;
pub fn ready() -> Signal<bool> { Signal::derive(|| true) }
pub fn warm() {}
pub fn text_size(text: &str, _bold: bool, _wrap: Option<f64>) -> (f64, f64) { (text.chars().count() as f64 * 4.8, 12.) }
