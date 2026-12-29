# The library benchmark edits another worksheet and reports success

**Open · 2026-12-29 · DNA Calc test tooling**

In `model-drive`, the direct library route can time a change to the wrong sheet. Reading the target straight back shows the expected 71, even though the requested cell still contains 12. Only a formula on a third sheet reveals which input changed. This happened in the driver's in-memory workbook. It did not overwrite the source file.

## Reproduce

From the repository root on Linux with Rust, Python and uv:

```sh
cargo build --locked --config 'profile.dev.package."*".opt-level=0' -p model-drive -p calc-hosting-ffi
uv run --no-project --with xlsxwriter==3.3.7 python docs/reviews/codex/cases/drive-sheet.py target/debug
```

The [case](cases/drive-sheet.py) puts 11 in A1 of `Jan '26` and 12 in A1 of `Jan ''26`. The second name has two consecutive apostrophes. Two formulas on Totals point to the two cells respectively. Write 71 to the second sheet's A1 and read it back. Each route starts from the same file and exits 0. The test checks the number bits before and after and fails on `lib`.

| Route | Totals before | Target read before | Totals after | Target read after |
|---|---|---:|---|---:|
| Object model | 11, 12 | 12 | 11, 71 | 71 |
| Direct library | 11, 12 | 11 | 71, 12 | 71 |

**Expected:** only the second amount changes. The [case format](../../../tools/model-drive/src/case.rs#L110-L122) separates the worksheet name from the cells at the last `!`, retaining the name literally. The [driver](../../../tools/model-drive/README.md) uses the same case over both routes. With `Jan 26` instead of `Jan ''26`, both give 11, 71. In a separate workbook `O'Brien` alone as a case target was refused on `lib`, and `O''Brien` read the former sheet's amount and name. The object model reached both. Names containing spaces, accents, an exclamation mark or a cell address worked over both routes.

## Where the names diverge

`tools/model-drive/src/library.rs:251–258` passes the literal name to Worksheets. In contrast `full` at lines 303–305 wraps the name in single quotes without doubling its apostrophes. The resulting `'Jan ''26'!A1` denotes the first cell. The second requires `'Jan ''''26'!A1` by [the project's reference rule](../../../crates/calc-value/src/address.rs#L35-L39). The same conversion serves writes, formula entry and reads at lines 327–333, 346–350 and 358–366. Check block edits and cell-by-cell runs too.

Reproduced on an isolated clean build of master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux x86-64, Rust 1.94.1, XlsxWriter 3.3.7, automatic calculation, one repetition, default processor and workers. No macros, add-ins or random inputs. Reviewed `9ae7ce05d`. Checked prior reviews and both trackers. The related dc-17spk.29 was about JavaScript and Office.js, not this driver.
