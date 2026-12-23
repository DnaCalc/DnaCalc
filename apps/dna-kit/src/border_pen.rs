//! What Draw Border, Draw Border Grid and Erase Border do on the sheet until they are switched off, and the line
//! they draw. The window keeps both, also while another tab of the ribbon is shown.

use calc_skin::{BorderLine, EdgeStroke, FormatColor};
use leptos::prelude::*;

pub use dna_skin_runtime::commands::BorderTool;

#[derive(Clone, Copy)]
pub struct BorderPen {
    pub tool: RwSignal<Option<BorderTool>>,
    pub stroke: RwSignal<EdgeStroke>,
}

impl Default for BorderPen {
    fn default() -> Self {
        Self {
            tool: RwSignal::new(None),
            stroke: RwSignal::new(EdgeStroke { line: BorderLine::Thin, color: FormatColor::Automatic }),
        }
    }
}

impl BorderPen {
    /// Changes the line. A line is chosen to draw with it, so choosing one takes up the pen.
    pub fn choose(self, change: impl FnOnce(&mut EdgeStroke)) {
        self.stroke.update(change);
        self.tool.update(|tool| if !matches!(tool, Some(BorderTool::Grid)) { *tool = Some(BorderTool::Line) });
    }

    /// What the status bar says while a tool is on.
    pub fn notice(self) -> Option<&'static str> {
        Some(match self.tool.get()? {
            BorderTool::Line => "Draw Border. Click a line of the sheet or drag over cells, and press Esc to stop.",
            BorderTool::Grid => "Draw Border Grid. Click or drag over cells, and press Esc to stop.",
            BorderTool::Eraser => "Erase Border. Click a border or drag over cells, and press Esc to stop.",
        })
    }
}
