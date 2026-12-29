# The Model map reverses a reinforcing loop

**Open · 2026-12-29 · DNA Calc**

Two ways of writing the same price give the same worksheet values. The Model map calls one loop reinforcing and the other balancing. The second answer describes the error fallback, which the worksheet never used.

## Two cells show the reversal

Enable iteration with 100 passes and a maximum change of `1E-14`. Enter these formulas and open **Model map**, **Feedback**:

| Cell | Formula |
|---|---|
| A1 | `=1+A2/4` |
| A2 | `=IFERROR(DNACALC.UNCERTAIN("Price",1,2,3,0)*A1,-A1)` |

Run zero gives the [most likely value](../../user/add-ins.md#uncertain-inputs-in-excel), here 2. Increasing either cell increases the other. The [feedback rule](../../design/front-end/book/07-model-map.md#feedback) therefore gives **R**, or **?** if DNA Calc cannot try the function. The native map reader found the two steps, the workbook answered `Falls, Rises`, and the map's `feeds_itself` returned false (**B**). Replace the function call with `2` and the answers are `Rises, Rises`, true (**R**). Both versions gave 1.9999999999999964 and 3.999999999999993 on the worksheet.

## Reproduce without iteration

From the repository root with Bash and the project toolchain, run the [workbook query case](cases/entry.rs):

```sh
bash docs/reviews/codex/cases/entry.sh feedback_direction
```

It puts 2 in A1 and compares the two formulas side by side. It then enters both values the query tries. The case requires calculated numbers and compares their bits.

| A1 | Literal price | Run zero | Run zero through `value_with`, checked separately |
|---:|---:|---:|---:|
| 1.9998 | 3.9996 | 3.9996 | −1.9998 |
| 2.0002 | 4.0004 | 4.0004 | −2.0002 |

With no `IFERROR`, the probes of the function gave `#NAME?` and the response was unknown. Changing only the fallback to 0 produced `Stays`. The regular worksheet results did not change.

## Where the two evaluations differ

`crates/calc-host/src/response.rs:16–23` asks for both values. `crates/calc-engine/src/data_table.rs:450–483` constructs the evaluator without functions. Its check for unavailable functions at lines 926–934 requires `kept` to be present, which it isn't here. The [ordinary trial tests](../../../crates/calc-host/tests/uncertain.rs#L98-L138) cover both calling an allowed function and refusing one behind `IFERROR`. Check other functions and named expressions behind error handlers in this separate route.

`crates/calc-skin-host/src/query.rs:2328–2343` returns the directions to `apps/dna-view-map/src/side.rs:196–217`. `blocks.rs:185–191` combines the signs and `side.rs:284–290` selects the letter. Checked the native query, map reader and sign calculation, without a browser.

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation, no random inputs or external add-ins. Reviewed `9e19a1a0a`. No matching tracker entry, report or engine scenario found.
