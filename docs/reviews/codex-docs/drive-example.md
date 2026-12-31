# The model-drive loan example stops with “it has no name”

**Dead end for the first benchmark.** Linux x86-64, Rust 1.94.1, `588c3093`. Tested with the C library from libraries-v0.3.1 (`acc14436`).

1. In a fresh copy run `cargo xtask bench --models --save cases` from `tools/model-drive/README.md`. It generates the loan and other models. To get the command used below, also run `cargo build -p model-drive --locked` and put `target/debug` on PATH.
2. In an empty directory put [loan-s.xlsx](cases/drive/loan-s.xlsx) from the generated cases. Beside it save the README's JSON block verbatim as [loan-s.drive.json](cases/drive/loan-s.drive.json). Use the printed example here, since the generated JSON is different.
3. Set `lib` to the absolute path of the extracted C package's `lib/libdnacalc.so`. Run `model-drive run loan-s.drive.json --route lib --out first --library "$lib"`.
4. For a control, give the JSON object a top-level string field named `case` with the value `loan-s`. Run again with a new output folder and `--repeat 3`.

**Observed** — Step 3 exits 2 with `loan-s.drive.json: it has no name`. The control succeeds and writes both result files. With the case name but without the library option the command exits 1. The generator alone also left no model-drive executable on PATH.

**Expected** — A reader should be able to use the page's only case example. The text should identify the required case name, how the driver is built, and that both Linux routes need the library path. The filename does not supply the name.

**Reproduction** — 2/2 fresh input and output directories and driver processes using the generated workbook. In both controls, the lib and model routes agreed on all 155 reported entries.
