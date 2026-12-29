# SHEET loses a worksheet when its name changes case beyond ASCII

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` all three formulas calculated the same number, 1, including the uppercase text lookup.

## Original failure

Reproduced on a clean build of master `846a73c0e7c8b2a642a6b65382c45df6b3a59cbb`. The text lookup dates to `23cd18633`.

A model that calculates the sheet number from supplied text gets `#N/A` for `MÄRZ` even though a reference to `MÄRZ` resolves to the existing sheet `März` in the same workbook. This can break a formula driven by an uppercased month name.

## Reproduce

Run the [one-sheet case](cases/sheet-case.json) from the repository root.

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/sheet-case.json --count 0 --out target/sheet-case.txt
grep 'März!A' target/sheet-case.txt
```

| Cell | Entered formula | Actual | Expected |
|---|---|---|---|
| A1 | `=SHEET("MÄRZ")` | `e:2042` (#N/A) | 1 |
| A2 | `=SHEET('MÄRZ'!B1)` | 1 | 1 |
| A3 | `=SHEET("März")` | 1 | 1 |

Here 1 is `n:3ff0000000000000`. The second and third cells are controls. In a separate workbook with two sheets and 8 in März!A1, the engine also resolves `INDIRECT("'MÄRZ'!A1")` to 8. With `May` and `MAY` the text lookup succeeds. A Greek lowercase and uppercase delta reproduces the mismatch.

The requirement comes from [HostFacts::sheet_named](../../../crates/calc-func/src/call.rs#L366-L367), which specifies any case, and the binder's lookup in this very workbook. The exact Unicode folding rules used by Excel are a separate measurement. This finding makes no claim about them.

## Likely cause

`crates/calc-func/src/catalogue/host_facts.rs:501` asks the host for the sheet by name. `crates/calc-engine/src/read.rs:3360–3374` uppercases only ASCII letters. The reference catalogue in the same file (536–541, 747 onward) uses Unicode uppercase, and `crates/calc-formula-host/src/fixture.rs:202–210` uses Unicode lowercase. Check callers that resolve text independently of the catalogue, including defined names and cross-sheet references. No general normalization change is needed to demonstrate the mismatch on this simple pair.

Checked prior reviews and trackers, including dc-m3u on sheet-name rules and the XLL sheet lookup work. No duplicate for the worksheet function found.
