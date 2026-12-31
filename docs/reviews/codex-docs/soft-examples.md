# All five “Complete examples” links in the soft_x87 Linux package lead to missing files

**Confusion for someone trying the library offline.** Linux x64, soft_x87 v0.1.0 at `9957926f22b47f46ed875f8cb815a85d557acf7f`.

1. In an empty directory unpack the release with `tar xzf soft_x87-0.1.0-linux-x64.tar.gz`. Enter `soft_x87-0.1.0-linux-x64`.
2. Open the included README.md at “Complete examples”. Follow the folder link and the individual Python, JavaScript, C#, C and Rust links. For example, try `ls gists/javascript/amounts.mjs`.
3. Follow the `tests/answers` link under “Special numbers”. Compare both folders with the source at the same tag.

**Observed** — All seven relative links fail. The extracted directory contains only LICENSE, README.md, include and lib. All five programs and the processor evidence exist in the source.

**Expected** — Tell readers the examples need the source tree, and direct them to the tag’s [example programs](https://github.com/DnaCalc/soft_x87/tree/v0.1.0/gists) and [recorded answers](https://github.com/DnaCalc/soft_x87/tree/v0.1.0/tests/answers). This occurs before the separate [C compile command problem](soft-c-path.md).

**Reproduction** — 2/2 independent extractions in fresh folders. The archive passed SHA256SUMS each time.
