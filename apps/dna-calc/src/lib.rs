//! DNA Calc's page, shell and skins over the neutral application model.
//! Commands and projections cross `dna_calc_model::WorkbookTransport`. Workbook composition
//! and the existing SVG projection adapters live in the separate dna-calc-worker binary.
//! This package's normal dependencies contain no CalcHost, CalcEngine or document codec.
//! The headless tests explicitly inject the worker's transport; the page uses a browser worker.

mod addin_ribbon;
mod addins;
pub mod app;
pub mod atlas;
pub mod browser_fs;
pub mod canvas;
pub mod cells;
mod charts;
pub mod clipboard;
mod commands;
pub mod controller;
mod format;
pub mod grid;
pub mod ledger;
mod macros;
mod model_adapter;
mod names;
pub mod notebook;
mod page_setup;
mod pivots;
pub mod port;
mod presentation;
mod printing;
mod review;
pub mod sheets;
pub mod skin;
pub use dna_formula_ui::style;
mod tables;
pub mod tree;
pub mod web;
pub mod wire;
pub mod workbook_command;

mod files;
