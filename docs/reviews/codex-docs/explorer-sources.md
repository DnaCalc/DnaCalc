# Two missing source lines block the UI Explorer’s final data file

**Dead end at the source check.** DNA Calc `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux and Node. I reproduced the missing references independently of the browser. The full capture was not checked because Playwright and Chromium need a download.

1. Start in a fresh copy of this revision. Read “Make it again” and “Where its facts come from” in `docs/guide/ui-explorer/README.md`. The guide says that capture stops if the source line for a part is gone.
2. From the root run `node part-links.mjs` with [this check](cases/part-links.mjs) copied there. It checks each file and text fragment the same way as `place` in `docs/guide/ui-explorer/capture.mjs`, without needing the web page.
3. Look up the Notebook and Model map entries in `docs/guide/ui-explorer/parts.json`. Confirm with `grep -n 'fn spec' apps/dna-view-{notebook,map}/src/lib.rs` in Bash. Then repeat with `'fn install'`.
4. Follow `parts.map` in capture.mjs. It calls `place(source)` for every part before it writes data.json and copies index.html.

**Observed** — Two of 47 parts refer to missing text. Both ask for `fn spec`. Neither Rust file contains it. Notebook registers in `install` on line 76 and Model map on line 57. The other 45 part references and nine concept references resolve. The script throws at a missing fragment, so a run reaching this step cannot finish writing the promised explorer.

**Expected** — The supplied parts should lead to existing declarations before a reader undertakes the page build and capture. The guide should identify the current registration locations and let readers know they can check these references before opening a browser.

**Reproduction** — 2/2 fresh source exports and separate Node processes gave the same two failures. The documented browser command itself stopped earlier at the missing Playwright dependency in both folders. That environment limitation is separate.
