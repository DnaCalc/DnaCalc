//! Which processor's last bits a calculation has: the `processor` setting of the libraries and the
//! application (dc-vnkxi, docs/design/x87-in-calc-func.md).

use crate::ported::excel_numeric::backend_name;
use crate::value::{NumericMode, ProcessorModel};

/// The choice a person or a host makes, before a calculation starts. Excel's functions differ
/// between processors only through four x87 instructions, and there mostly in the last bit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Processor {
    /// This machine's processor where the build can use it, as Excel does. On a Mac with an Apple
    /// processor the Intel model, as Excel for Windows gives on Intel (Govert, 2026-12-27), and
    /// the AMD model elsewhere (a browser, ARM under Linux and Windows).
    #[default]
    Default,
    /// This machine's own processor.
    This,
    /// The software model of Intel's processors, the same on every machine.
    Intel,
    /// The software model of AMD's processors, the same on every machine.
    Amd,
}

/// [`Processor::This`] was asked of a build that does not use the machine's own x87 instructions:
/// a browser, ARM, or a build that chose a software model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessorUnavailable;

impl std::fmt::Display for ProcessorUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This build cannot calculate with the machine's own x87 instructions")
    }
}

impl std::error::Error for ProcessorUnavailable {}

/// What [`Processor::Default`] is, on a Mac with an Apple processor and elsewhere.
fn default_mode(apple: bool) -> NumericMode {
    if apple { NumericMode::Model(ProcessorModel::Intel) } else { NumericMode::Fast }
}

impl Processor {
    /// The numeric mode that calculates as this choice.
    pub fn numeric_mode(self) -> Result<NumericMode, ProcessorUnavailable> {
        match self {
            Self::Default => Ok(default_mode(cfg!(all(target_os = "macos", target_arch = "aarch64")))),
            Self::This if Self::in_use(&NumericMode::Fast) == Self::This => Ok(NumericMode::Fast),
            Self::This => Err(ProcessorUnavailable),
            Self::Intel => Ok(NumericMode::Model(ProcessorModel::Intel)),
            Self::Amd => Ok(NumericMode::Model(ProcessorModel::Amd)),
        }
    }

    /// Whose last bits a calculation under `mode` has: never [`Processor::Default`].
    pub fn in_use(mode: &NumericMode) -> Self {
        match mode {
            NumericMode::Model(ProcessorModel::Intel) => Self::Intel,
            NumericMode::Model(ProcessorModel::Amd) => Self::Amd,
            NumericMode::Fast | NumericMode::Exact(_) => match backend_name() {
                "hard" => Self::This,
                "hybrid-intel" | "soft-intel" => Self::Intel,
                _ => Self::Amd,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_apple_processor_calculates_as_intel_by_default() {
        assert_eq!(Processor::in_use(&default_mode(true)), Processor::Intel);
        assert_eq!(default_mode(false), NumericMode::Fast);
    }
}
