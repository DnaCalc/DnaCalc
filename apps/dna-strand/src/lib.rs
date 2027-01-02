//! Strand: DNA Calc's design tokens (dc-xib), ported from DnaTreeCalc's `dnacalc-strand` crate
//! (DnaTreeCalc bf6dfd7, `src/dnacalc-strand/src`), whose design authority is DnaTreeCalc's
//! `docs/ux/redesign/STRAND_DESIGN_LANGUAGE.md` (summarised in this repository's
//! `docs/plan/STRAND.md`).
//!
//! Framework-free and dependency-free: the palette ([`palette`]), the contrast law and its tests
//! ([`contrast`]: every sanctioned foreground/background pair is checked in the tests, so a
//! palette change that breaks a pair fails the build), block geometry and motion ([`geometry`]),
//! the three themes and two densities ([`theme`]), a look made of a desktop's own colors ([`desktop`]), the `--dna-*` custom properties ([`css`]) and
//! and the stylesheet both apps load ([`css::stylesheet`]). The legacy crate's identity badges, which
//! marked the dual-profile model's profiles, are left behind with that model.
//!
//! Nothing here is final: the hex values are the current best answer, held to the contrast law,
//! not frozen constants.

/// DNA Calc's sign: the application's icon.
pub const SIGN_SVG: &str = include_str!("../icons/dna-calc.svg");
/// DNA Calc's name in the lettering of the DNA Kode logo, to stand beside the sign (STRAND.md 4.2). "Calc" takes the
/// color of the text around it; a style may give "DNA" (`.dna-name-dna`) another.
pub const NAME_SVG: &str = include_str!("../icons/dna-calc-name.svg");

pub mod contrast;
pub mod css;
pub mod desktop;
pub mod geometry;
pub mod palette;
mod resolve;
pub mod theme;

pub use contrast::{SANCTIONED_PAIRS, SanctionedPair, contrast_ratio, relative_luminance};
pub use css::{css_custom_properties, stylesheet};
pub use desktop::{DesktopColors, DesktopLook, Edge, Edges, mix, readable};
pub use geometry::{
    GAP_SCALE, MOTION_DURATION_MAX_MS, MOTION_DURATION_MIN_MS, RADIUS_CARD, RADIUS_CHIP,
    RADIUS_PANEL, REDUCED_MOTION_FLAG,
};
pub use palette::Rgb;
pub use resolve::{ContrastReading, ResolvedTheme, ThemeError, resolve, resolve_draft};
pub use theme::{COCKPIT_DARK, COCKPIT_LIGHT, Density, HIGH_CONTRAST, Theme, ThemeTokens};
