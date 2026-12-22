//! A whole `style` in one attribute, set through the CSS object model.
//!
//! Leptos writes `style="…"` strings with `setAttribute`, which a page served with `style-src 'self'` refuses
//! (`apps/dnacalc/src/serve.rs`). `cssText` says the same and is allowed there.
use leptos::tachys::{html::style::IntoStyle, renderer::types::Element};
use leptos::wasm_bindgen::JsCast;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CssText(pub(crate) String);

impl CssText {
    /// The declarations that have a value.
    pub(crate) fn of<'a>(declarations: impl IntoIterator<Item = (&'a str, Option<String>)>) -> Self {
        Self(declarations.into_iter().filter_map(|(name, value)| Some(format!("{name}:{};", value?))).collect())
    }

    pub(crate) fn and(mut self, css: Option<String>) -> Self {
        self.0.extend(css);
        self
    }

    fn set(&self, element: &Element) {
        if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() {
            element.style().set_css_text(&self.0);
        }
    }
}

impl IntoStyle for CssText {
    type AsyncOutput = Self;
    type State = (Element, Self);
    type Cloneable = Self;
    type CloneableOwned = Self;

    fn to_html(self, style: &mut String) {
        style.push_str(&self.0);
    }

    fn hydrate<const FROM_SERVER: bool>(self, element: &Element) -> Self::State {
        (element.clone(), self)
    }

    fn build(self, element: &Element) -> Self::State {
        if !self.0.is_empty() {
            self.set(element);
        }
        (element.clone(), self)
    }

    fn rebuild(self, state: &mut Self::State) {
        if self != state.1 {
            self.set(&state.0);
            state.1 = self;
        }
    }

    fn into_cloneable(self) -> Self {
        self
    }

    fn into_cloneable_owned(self) -> Self {
        self
    }

    fn dry_resolve(&mut self) {}

    async fn resolve(self) -> Self {
        self
    }

    fn reset(state: &mut Self::State) {
        state.1 = Self::default();
        state.1.set(&state.0);
    }
}
