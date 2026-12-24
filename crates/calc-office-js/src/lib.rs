//! Office.js face 1, host side (dc-17spk.5; docs/architecture/API_FACES.md 5.1-5.4).
//!
//! An Office Add-in page runs in its own webview and uses the clean-room client library
//! ([`CLIENT`]). That library queues operations on proxy objects and
//! sends them as one [`BatchRequest`] per `context.sync()`. [`Executor`] runs a batch against any
//! [`calc_object_model::ObjectModel`] and answers a [`BatchReply`]. [`manifest`] loads the
//! add-in's XML or unified JSON manifest.

mod events;
pub mod exec;
pub mod manifest;
pub mod map;
mod members;
pub mod wire;

/// The client library, and the port that joins the frame it runs in to its host: a script to run before the
/// add-in's own.
pub const CLIENT: &str = concat!(
    include_str!("../client/office.js"),
    "\n",
    include_str!("../client/frame.js")
);

pub use events::OfficeEventBuffer;
pub use exec::{BatchProgress, Executor, PausedBatch};
pub use wire::{BatchReply, BatchRequest, Op, WireValue};
