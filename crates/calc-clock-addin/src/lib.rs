//! `DnaCalc.Clock.xll`: the clock of a model made with DNA Calc's Model map, for Excel on Windows.
//!
//! DNA Calc has this clock built in and answers `=RTD("DnaCalc.Clock",…)` itself. Excel asks the registry for the
//! name. Opening this add-in in Excel once writes that entry, for the current user and without administrator rights.
//! From then on Excel starts the clock by itself when a workbook needs it. Clearing the add-in's tick in Excel's
//! Add-Ins window removes the entry, and so does `regsvr32 /u`.
//!
//! The clock only counts: it never reads the workbook and has no functions or commands. The counting is calc-clock's,
//! which DNA Calc uses too.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-clock-addin is native-only");

#[cfg(windows)]
mod register;
#[cfg(windows)]
mod rtd;
#[cfg(windows)]
mod xll;
