//! What the program does while it starts, for finding what a slow start waits for. With `DNACALC_START_TIMES=1`
//! in its environment it writes each step and the milliseconds since its first one to stderr; else [`note`]
//! does nothing. `start-pc.mjs` reads them beside the page's own times.

use std::{
    sync::OnceLock,
    time::Instant,
};

/// Says that `step` is reached.
pub fn note(step: &str) {
    static BEGAN: OnceLock<Option<Instant>> = OnceLock::new();
    let began = BEGAN.get_or_init(|| std::env::var_os("DNACALC_START_TIMES").map(|_| Instant::now()));
    if let Some(began) = began {
        eprintln!("start: {:6} {step}", began.elapsed().as_millis());
    }
}
