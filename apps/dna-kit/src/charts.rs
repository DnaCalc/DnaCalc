//! The chart that is selected alone, which the commands of the Chart Design tab show and change.

use std::sync::Arc;

use calc_skin::ChartFacts;
use calc_skin::grid::Sheet;
use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct SelectedChart {
    pub sheet: Sheet,
    pub name: String,
    pub facts: ChartFacts,
}

/// The worksheet states it from the objects it draws, so it costs the window no question to the host.
#[derive(Clone, Copy)]
pub struct ActiveChart(pub RwSignal<Option<Arc<SelectedChart>>>);

impl Default for ActiveChart {
    fn default() -> Self {
        Self(RwSignal::new(None))
    }
}
