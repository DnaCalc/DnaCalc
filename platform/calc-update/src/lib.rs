//! How an installed DNA Calc becomes a newer one, by itself and safely.
//!
//! - [`release`]: the list of a release's files, which counts only with the signature of DNA Calc's owner;
//! - [`patch`]: a new file as the old one and what is different;
//! - [`Place`]: one installation, the folder its updates are prepared in, and the programs that run from it;
//! - [`Place::check`]: asks the site, and prepares a newer release beside the installed one;
//! - [`finish`]: exchanges the files once nothing runs from them, and goes back when that fails.
//!
//! What the order of things guarantees: nothing is run or installed that the signature does not cover; the program's
//! file is replaced in one step, last, so that at every moment there is a whole program to start; and an exchange that
//! was cut off is taken back or completed at the next start. The design, with its reasons:
//! docs/architecture/APP_UPDATES.md.
//!
//! Native only. It has no product dependency, and it knows no HTTP: the program gives it its own.

#[cfg(target_arch = "wasm32")]
compile_error!("calc-update is native-only: a page in a browser is as new as its site");

pub mod finish;
pub mod patch;
mod place;
pub mod release;
mod stage;

pub use place::{Entry, Held, Kind, Place, Program, Running, forget};
pub use release::Release;
pub use stage::{Found, Get};

use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

/// The SHA-256 of a file, in small hexadecimal digits.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0u8; 1 << 16];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex(&hash.finalize())),
            read => hash.update(&part[..read]),
        }
    }
}

/// The SHA-256 of these bytes, in small hexadecimal digits.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
