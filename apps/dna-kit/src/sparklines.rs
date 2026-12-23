//! The sparkline of the active cell, which the commands of the Sparkline tab show.

use std::sync::Arc;

use calc_skin::Sparkline;
use leptos::prelude::*;

/// The worksheet states it from the cells it shows, so it costs the window no question to the host.
#[derive(Clone, Copy)]
pub struct ActiveSparkline(pub RwSignal<Option<Arc<Sparkline>>>);

impl Default for ActiveSparkline {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}
