//! Authored charts drawn from calc-host's `ChartView`: [`chart_svg`] (the SVG the worker's pane shows)
//! and [`raster`] (pixels for `Chart.Export` and printing, text in the bundled open fonts only).

mod custom_geometry;
pub mod drawn;
mod hierarchy;
mod omml;
pub mod picture;
mod raster;
mod shapes;
mod svg;
pub use raster::{FONTS, export, install, raster};
pub use svg::{chart_comparison_svg, chart_svg, escape, places};
