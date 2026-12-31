# The view guide builds the page, then asks for a missing program to open it

**Dead end after a long build.** Linux x86-64, commit `588c3093ff7ac2e9d9e432896da5049fc68d2192`, Rust 1.94.1, wasm-bindgen 0.2.117, Node 25.8.1, four build jobs.

1. Start with a fresh working copy, no previously built `dnacalc` and the Rust, Node and wasm-bindgen tools available. Use the stock view for the first preview.
2. Follow “Try it, look at it” in `docs/guide/MAKE_A_VIEW.md`. Run `rustup target add wasm32-wasip1`. That target was already installed here.
3. Run `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 DNACALC_WEB_PROFILE=dev cargo xtask app bundle classic-preview --out target/page`. Wait for the successful bundle summary.
4. Run the next printed command, `target/debug/dnacalc serve --assets target/page`.

**Observed** — Both runs produced 23 files in target/page totaling 357,518,581 bytes. Both then stopped at step 4 with “no such file or directory: target/debug/dnacalc” and exit 127. There was no address to open. The first bundle took about 27 minutes with the task runner already built. The second took about 37 minutes from an empty target directory.

**Expected** — The guide promises an address for the browser. It needs to say that the page and the native command are built separately and how to obtain the server before this step. The page build also expects Node and the matching wasm-bindgen CLI on PATH.

**Reproduction** — 2/2 separate working copies and page builds. As a control, the released 0.3.0 Linux CLI with `serve --assets target/page` announced a loopback address for both bundles. Both servers were stopped immediately. No browser rendering or scenario playback was checked.

**Additional check** — After the second failure I ran `cargo build -p dnacalc` separately. The exact command in step 4 then announced a loopback address. I stopped that process too.
