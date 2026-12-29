# Two files called scenario.json can hide a changed workbook

**Open · 2026-12-29 · DNA Calc test tooling**

`xtask systems compare` reports a pass when one run changes an answer from 16 to 19 or leaves out the entire workbook. The workbook fuzzer wrote both sets of answers correctly. The comparison counted only the second workbook.

## Reproduce

From the DnaCalc root on Linux with Bash and jq:

```sh
cargo build --locked --config 'profile.dev.package."*".opt-level=0' -p xtask --bin xtask -p workbook-cases --bin workbook-fuzz
bash docs/reviews/codex/cases/scenario-pair.sh target/debug
```

The [case](cases/scenario-pair.sh) runs the same two tools as the [system comparison](../../../tools/xtask/src/systems.rs#L391-L396). Both runs are local. Only the two system labels are synthetic. The script never edits the answers.

1. Save `sales` and `stock` in separate folders as `scenario.json`. Both have `Data!B1=A1*3` and `C1=B1+1`. Change A1, undo, redo. For sales, 2 then 5 gives **7, 16, 7, 16** in C1. For stock, 8 then 9 gives **25, 28, 25, 28**.
2. Run `workbook-fuzz values` with sales first and stock second. Each contributes 12 cell readings and one saved file digest. Compare this with stock alone, then with both but changing the sales input to 6. C1 now gives **7, 19, 7, 19**.

| Inputs | Lines in the two files | Reported same | Reported missing | Compare exit |
|---|---:|---:|---:|---:|
| Distinct filenames, identical cases | 26 and 26 | 26 | 0 | 0 |
| Distinct filenames, omit sales | 26 and 13 | 13 | 13 | 1 |
| Same filename, omit sales | 26 and 13 | 13 | 0 | 0 |
| Same filename, change sales | 26 and 26 | 13 | 0 | 0 |

**Expected:** the last two comparisons must fail, or the tools must reject ambiguous inputs. [Every system](../../../docs/maintenance/EVERY_SYSTEM.md#L50-L53) requires the answer lines to agree. The [existing test](../../../tools/xtask/src/systems.rs#L763-L779) counts both changed and missing values. The last two reports instead say `passed: true`, `different_values: 0`. The script exits 1 on the false passes. Reversing the two files on just one side made all 13 comparisons disagree.

## Where to look

[The reader](../../../tools/workbook-cases/src/fuzz.rs#L149-L161) keeps the filename stem, dropping both the directory and the scenario's own name from its identifier. [The writer](../../../tools/workbook-cases/src/fuzz/values.rs#L40-L73) then emits `scenario/1/Data!C1` twice. [The comparison](../../../tools/xtask/src/systems.rs#L587-L609) collects those rows into a map before [counting them](../../../tools/xtask/src/systems.rs#L686-L726). Only the last value survives. Check names shared with generated cases such as `made-0` too.

All 166 kept files under `tools/workbook-cases/cases` have distinct stems. I found no evidence of a false pass in the default nightly bank. The name `scenario.json` is common when supplying cases by path: 1,178 engine fixtures use it. The separate `engine` topic takes another route.

Reproduced on clean isolated DNA Calc master `0354694cb47f90a30077b521e7c3ef08512fc721`, Linux x86-64, Rust 1.94.1, default calculation settings, `--count 0`, no random input. Reviewed `b63c29c5a` and `af7c2c3c0`. Checked the trackers and earlier reviews.
