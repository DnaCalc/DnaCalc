# Moving a paused clock breaks its next step

**Open · 2026-12-29 · DNA Calc**

Insert a column before a model and its clock still shows the right tick. The next step gives `#N/A` in the clock and in a formula that reads it. Inserting before the control alone works.

## Move one clock and its control

1. In a new workbook with the built-in clock, enter `0` in B1, `=RTD("DnaCalc.Clock",,"plant","tick",2,FALSE,B1,0)` in A1 and `=A1+10` in C1. There is only one clock. It starts at 0 and stays paused.
2. Change B1 to 1. The clock shows 1. Insert an entire column at A. B1 now contains the clock, reading C1. D1 contains `=B1+10`. Both still show 1 and 11.
3. Change C1 to 2. This is the increment used by [Step](../../../apps/dna-view-map/src/clock.rs#L61-L64). Compare with a fresh run inserting at B instead.

| Insert at | Clock after insertion | Control | Clock after step | D1 after step |
|---|---|---|---|---|
| B | A1 | C1 | 2 | 12 |
| A | B1 | C1 | #N/A | #N/A |

The [clock rule](../../../crates/calc-clock/src/lib.rs#L3-L9) identifies a model by name. With no reset or running time, a [change of steps](../../../crates/calc-clock/src/lib.rs#L82-L98) advances it once. Both runs should give 2 and 12. The control values, model name and rewritten clock formula are identical.

## Reproduce

Run the [workbook case](cases/entry.rs) from the repository root with Bash and the project toolchain:

```sh
bash docs/reviews/codex/cases/entry.sh moved_clock
```

It checks the stored formula, calculated provenance and number bits through the native workbook service. Separately, inserting row 1 and editing B2 gave the same failure. Full calculation kept the error. Undo of the step restored 1 and Redo returned `#N/A`.

**Hypothesis:** [ModelClock::connect](../../../crates/calc-host/src/model_clock.rs#L224-L246) accepts the existing topic without comparing callers. When the step changes, the new address may look like a second controller. Check moves of the controller separately from copies that really would introduce a second clock.

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation. No timer, external server, Excel or Windows add-in involved. Reviewed `b47968000` and `85b7ab38c`. No matching tracker entry, review or engine fixture found. The Windows registration question in dc-hul4 does not apply here.
