//! Where DNA Calc's installer puts things on Windows. The installer, the updater and the program all read it here.
//!
//! **Not final.** The owner settles the locations before the first release that has them (docs/plan/ONE_FOLDER.md, "What a
//! later change costs"). Until then a change is made here, in the scripts that the plan names, and nowhere else.

/// The main folder, in `%LOCALAPPDATA%\Programs`. A fork's has the name of its settings folder.
pub const MAIN: &str = "DnaCalc";
/// The main folder up to 0.3.0. Nobody gets updates there any more.
pub const BEFORE: &str = "DNA Calc";
/// DNA Calc IDE, below the main folder.
pub const IDE: &str = "IDE";
/// CalcVBA's programs for the IDE and other editors, below the main folder.
pub const CALCVBA: &str = "CalcVBA";
