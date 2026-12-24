//! A file as a browser that reads Brotli gets it, compressed as strongly as it can be. That takes a minute for each
//! 20 MB, so it is done once when a site is packed, not while a browser waits.

/// `bytes` compressed with Brotli, read back and compared.
pub fn brotli_copy(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let params = brotli::enc::BrotliEncoderParams {
        quality: 11,
        // The largest window every browser reads.
        lgwin: 24,
        size_hint: bytes.len(),
        ..Default::default()
    };
    let mut small = Vec::new();
    brotli::BrotliCompress(&mut &bytes[..], &mut small, &params).map_err(|e| e.to_string())?;
    let mut back = Vec::with_capacity(bytes.len());
    brotli::BrotliDecompress(&mut &small[..], &mut back).map_err(|e| e.to_string())?;
    if back == bytes { Ok(small) } else { Err("the compressed copy does not give the file back".to_owned()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_file_gets_a_copy_that_reads_back() {
        let text = "the same line again and again\n".repeat(4000);
        let small = brotli_copy(text.as_bytes()).unwrap();
        assert!(small.len() < 200, "{}", small.len());
    }
}
