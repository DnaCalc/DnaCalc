use super::{Batch, Result};
use crate::Sha256;
use std::collections::HashSet;

/// Hashes of the reference model's printable argument stream for one call.
/// The Excel capture protocol uses a separate domain and framing.
pub struct InputSummary {
    pub rows: u64,
    pub first_chunk_sha256: String,
    pub all_args_sha256: String,
    pub distinct: Option<u64>,
}

impl Batch {
    /// Scan the entire call, optionally retaining one 128-bit fingerprint per distinct invocation.
    /// Return the count even for a repeated exhaustive input so the caller can diagnose the recipe.
    pub fn scan(&self, call: usize, count_distinct: bool) -> Result<InputSummary> {
        let mut seen = count_distinct.then(HashSet::<[u8; 16]>::new);
        let mut first = Sha256::new();
        let mut all = Sha256::new();
        let mut line = String::new();
        self.visit(0..self.len(), call, |i, args| {
            line.clear();
            let mut fingerprint = seen.as_ref().map(|_| Sha256::new());
            if let Some(h) = &mut fingerprint {
                h.update(&(args.len() as u64).to_be_bytes());
            }
            for (j, arg) in args.iter().enumerate() {
                if j != 0 {
                    line.push(',');
                }
                let start = line.len();
                arg.write_token(&mut line);
                if let Some(h) = &mut fingerprint {
                    let encoded = &line.as_bytes()[start..];
                    h.update(&(encoded.len() as u64).to_be_bytes());
                    h.update(encoded);
                }
            }
            line.push('\n');
            all.update(line.as_bytes());
            if i < 65_536 {
                first.update(line.as_bytes());
            }
            if let (Some(set), Some(h)) = (&mut seen, fingerprint) {
                let hash = h.finish();
                set.insert(hash[..16].try_into().expect("128 bits"));
            }
            Ok(())
        })?;
        Ok(InputSummary {
            rows: self.len(),
            first_chunk_sha256: first.finish_hex(),
            all_args_sha256: all.finish_hex(),
            distinct: seen.map(|s| s.len() as u64),
        })
    }
}
