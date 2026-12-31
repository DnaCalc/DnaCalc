# Copying the soft_x87 Rust example into main stops at the last line

**Confusion for readers using the release README.** Linux x64, soft_x87 v0.1.0 at `9957926f22b47f46ed875f8cb815a85d557acf7f`. Rust 1.98.0 nightly.

1. In a fresh Rust 2024 binary project add soft_x87 v0.1.0. I used the local copy of the tag as a path dependency because Cargo was offline.
2. Open “Use it” → “Rust” in README.md from the Linux x64 archive. It is identical to the tag’s README. Put the whole Rust block, including its last line, inside `fn main() -> Result<(), soft_x87::NotModelled> { … }` in src/main.rs.
3. Run `cargo run`. For comparison, copy the README into the project and run `rustdoc --test README.md --edition 2024 -L dependency=target/debug/deps --extern soft_x87=target/debug/deps/libsoft_x87.rlib`.

**Observed** — Cargo stops with “expected one of `!` or `[`, found `Ok`” on the last line, which begins with `# Ok`. The documentation test passes both numeric assertions.

**Expected** — Readers need to know that the leading hash is a rustdoc marker visible in the distributed Markdown. When copying the example into a function returning Result, they should keep the final success expression without that marker. This is a copy-and-paste problem. The calculation and the separate complete Rust gist both worked.

**Reproduction** — 2/2 fresh projects with independent build directories. The rustdoc control passed twice.
