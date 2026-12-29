# A page add-in returns 47 directly but disappears when passed as a value

**Open · 2026-12-29 · DNA Calc**

The page host registers a worksheet function and runs it correctly. Binding that same function to a local name with LET, or passing it to LAMBDA, produces `#NAME?` before the add-in sees the argument. A formula that handles errors by returning zero silently reports 0 instead of 47.

## Reproduce without loading an external add-in

From the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/page-value.sh
```

The [case](cases/page-value.rs) uses the project's in-memory `StandIn` from `crates/calc-xll-page/src/tests.rs:47–100,148,204–211,235`. Register `Echo` with signature `BB` (one number in, one number out). It returns its argument. Join the page's functions as in `apps/dna-calc-preview-worker/src/xll.rs:39–42,61–63`. In one fresh workbook, enter each formula, finish calculation and inspect the calculated value. Clear the argument log before each entry.

| Formula | Result | Argument bytes received |
|---|---:|---:|
| `=ECHO(47)` | 47 | 9 |
| `=LET(g,LAMBDA(x,ECHO(x)),g(47))` | 47 | 9 |
| `=LET(g,ECHO,g(47))` | #NAME? | 0 |
| `=LAMBDA(f,f(47))(ECHO)` | #NAME? | 0 |
| `=IFERROR(LET(g,ECHO,g(47)),0)` | 0 | 0 |

**All five should give 47.** The [recorded Excel 16.0.20729 answers](../../../crates/calc-xll-host/tests/portable_loader.rs#L543-L552) for `LET(g,Real,g(4))` and `LAMBDA(f,f(4))(Real)` both show `double 4`. The [formula compiler](../../../crates/calc-fml/src/eval/compile.rs#L1023-L1045) specifies the same rule for a C API function. Passing a function directly to MAP has a different rule. None of these cases calls `xlfCall`, a [documented page limitation](../../design/PORTABLE_EXECUTION.md#L656-L668).

## Where the call can be lost

`crates/calc-xll-page/src/callbacks.rs:578–600` assigns an ID on registration. The compiler uses the IDs collected in `crates/calc-fml/src/callable.rs:409–412`. The native adapter provides `register_id` (`crates/calc-xll-host/src/native.rs:959`), but the page implementation (`crates/calc-xll-page/src/function.rs:274`) inherits `None` from `crates/calc-func/src/udf.rs:436–439`. That is the likely missing link. Also check multiple add-ins, since the page assigns IDs within a registration table.

Verified on an isolated clean build of `588c3093ff7ac2e9d9e432896da5049fc68d2192` while reviewing `287f5a54d`. Linux x86-64, Rust 1.94.1, default automatic calculation, no randomness. The [runner](cases/page-value.sh) exercises the page adapter and the real workbook service natively, without a browser, external binary or live Excel. All nine existing page adapter tests passed. No matching tracker report, review or engine fixture found.
