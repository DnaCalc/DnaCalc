# The full workbook library needs about 20 MB more than the size tables say

**Confusion when budgeting a browser download or native deployment.** Linux x64 and JavaScript packages from `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guide commit `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Download the Linux C tarball and the npm tarball from that release to an empty directory. Verify both with SHA256SUMS.
2. Extract them with `tar xzf dnacalc-libraries-0.3.1-linux-x64.tar.gz` and `tar xzf dnacalc-0.3.1.tgz`.
3. Run `wc -c dnacalc-libraries-0.3.1-linux-x64/lib/libdnacalc.so package/dnacalc.wasm`. Compare the uncompressed files with the tables in the extracted guide/README.md and package/README.md.

| File | Guide | Bytes measured | MiB |
|---|---:|---:|---:|
| libdnacalc.so | 66 MB | 90,959,712 | 86.7 |
| dnacalc.wasm | 44 MB | 66,907,592 | 63.8 |

**Expected** — The tables in `docs/guide/libraries/README.md` and `javascript.md` should give approximate sizes for the shipped files, with compressed transfer sizes distinguished. Neither decimal nor binary units explain these gaps. The JavaScript guide uses the table to advise choosing the smallest import.

**Reproduction** — 2/2 independent extractions per file, including one npm installation for the WebAssembly measurement.
