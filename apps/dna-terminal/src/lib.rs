//! DNA Calc in a terminal: a worksheet with Excel's keys, in 80 by 24 characters or more, over ssh as well.
//!
//! It is a second drawing of the window the page draws, over the same contract. What a cell shows, where a key leads,
//! what a command is called and what an edit does come from `calc_skin` and `dna_skin_runtime`; this crate turns key
//! presses into their input and their answers into characters. It never sees the engine. The program that starts it
//! implements [`Host`]: the carrier to the workbook, and the files.
//!
//! - [`Window`]: the client, its watches and what this window keeps for itself.
//! - `commands`: what each command does here. Names, conditions and keys come from the installation's catalogue.
//! - `keys`: a key press, first to an open question, then to the keymap, then to the text being typed.
//! - `draw`: the screen. `cells`: a cell's text and colors in characters. `sheet`: which rows and columns are where.
//! - `app`: the workbook's App, a page of inputs and results, in place of the sheet.
//! - `terminal`: the terminal itself: raw mode, events and the loop.
//!
//! What the contract cannot give a window without a page is listed in docs/design/front-end/TERMINAL_APP.md.

#[cfg(target_arch = "wasm32")]
compile_error!("dna-terminal is native-only");

mod app;
mod ask;
mod cells;
mod clipboard;
mod commands;
mod draw;
mod entry;
mod keys;
mod sheet;
mod terminal;
mod window;

pub use cells::Colors;
pub use draw::draw;
pub use terminal::{Options, run};
pub use window::{Host, Packets, Window};
