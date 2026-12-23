use serde::{Deserialize, Serialize};

/// The parts of a cell's format that a cell style sets. Applying the style leaves the other parts of a cell alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleParts {
    pub number: bool,
    pub alignment: bool,
    pub font: bool,
    pub border: bool,
    pub fill: bool,
    pub protection: bool,
}
