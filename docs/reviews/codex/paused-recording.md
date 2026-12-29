# The Model map saves a number that an error replaced

**Open · 2026-12-29 · DNA Calc**

While the clock is paused, an edit changes the measured value from 10 to `#N/A`. **Keep on a worksheet** writes 10 for that tick. The number survives saving and reopening the XLSX. The very same error one tick later leaves a gap.

## A three-tick recording

1. Enter `2`, `FALSE`, `0`, `0` in B1:E1, and `4` in G1. In A1 enter `=RTD("DnaCalc.Clock",,"review","tick",B1,C1,D1,E1)`. In F1 enter `=IF(G1=0,NA(),G1+A1)`.
2. Open the Model map. Put F1 on the [scope](../../design/front-end/book/07-model-map.md#ports-scope-and-log). Leave Hold off. Wait for calculation after each of these edits.

| Edit | Tick | F1 on the map | Last point recorded for F1 |
|---|---:|---:|---:|
| Start | 0 | 4 | 4 |
| D1 to 1 | 1 | 5 | 5 |
| G1 to 9 | 1 | 10 | 10 |
| G1 to 0 | 1 | #N/A | **10** |
| D1 to 2 | 2 | #N/A | gap |

3. Keep the recording on a worksheet. `Recording!A2:A4` holds 0, 1, 2. `B2:B4` holds 4, 10, blank before and after reopening. Expect 4, blank, blank. The [recorder's rule](../../../apps/dna-view-map/src/recording.rs#L11-L17) gives a gap where there is no number. The [existing test](../../../apps/dna-view-map/src/recording.rs#L209-L223) covers replacing a number within a tick and a missing number on a new tick, separately.

## Reproduce

From the repository root with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/map.sh
```

The [case](cases/map.rs) runs the native map reader, recording effect and Keep action with the shell's workbook service. It checks F1's calculated value and type before inspecting the recording. The [runner](cases/map.sh) puts the test in a build-directory copy of the map to reach those actions. No browser or real-time timer needed.

**Hypothesis:** the [canvas](../../../apps/dna-view-map/src/canvas.rs#L136-L150) passes only [numbers and logical values](../../../apps/dna-view-map/src/studio.rs#L112-L118). On a repeated tick, [Recording::take](../../../apps/dna-view-map/src/recording.rs#L43-L59) replaces the supplied points but leaves absent channels at their existing length, retaining the old last number. [Keep](../../../apps/dna-view-map/src/keep.rs#L25-L39) writes that number. Check the [log](../../../apps/dna-view-map/src/scope.rs#L324-L346) and other channels that stop showing numbers during a tick.

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation, built-in clock. Reviewed `79a7a2939` and `adfd703d9`. No matching review, tracker entry or engine scenario found.
