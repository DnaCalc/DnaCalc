# Calculate Sheet can displace the only Calculate Now

**[Repaired on January 2](https://github.com/DnaCalc/DnaCalc/commit/b8e43959d2b44070d57189fbcd13fd0b304af484).** On clean `9433c0ba3` the sheet can run first without losing the waiting workbook calculation. All 40 short and 132 longer trials saved 52. In the 56 cases that used to save 40, both sheet calculations now finish before the workbook runs. The example below describes the earlier build.

**After changing 11 to 23, the other sheet still shows 40 for `=A1+29`.** All three commands succeeded and calculation finished. The cell is marked stale. Paste Values turns that 40 into an ordinary number that survives another calculation, saving and reopening. Wait for Calculate Now to finish before asking for a sheet calculation or copying the total.

## One workbook, two independent sheets

1. Fill Sheet1 A1:A65 with `=ROW()`. On Sheet2 enter 11 in A1 and `=A1+29` in B1. Choose Manual, calculate the workbook and wait. B1 shows 40.
2. Change Sheet2 A1 to 23. Select Sheet1 A1. Send [Calculate Sheet](../../../apps/dna-skin-runtime/src/edits/sheet.rs#L72-L75), [Calculate Now](../../../apps/dna-skin-runtime/src/edits.rs#L131-L135), then Calculate Sheet again. Wait for each reply, with no extra calculation step between requests. Let all remaining work finish.
3. On Sheet2, copy B1 and paste only its value into C1. Calculate Now once more, save, reopen and rebuild. **B1 is now 52. C1 is still 40.** No iteration, volatile formula or second workbook is needed.

| Sheet1 formulas | Extra wait | Runs that started | B1 before copying | Reopened C1 |
|---:|---|---|---:|---:|
| 64 | None | Sheet, workbook, sheet | 52 | 52 |
| 65 | After Calculate Now | Sheet, workbook, sheet | 52 | 52 |
| 65 | None | Sheet, sheet | **40 stale** | **40** |

This differs from [joining repeated Calculate Now requests](../codex-answers.md#calculate-both-copiesmd). There is just one such request here. Neither sheet run covers the changed formula. [Calculate Now includes dirty formulas in the workbook](../../architecture/RECALC_CONTRACT.md#31-command-calc-host-normalizes-engine-executes). No edit or cancellation intervened. The command test does not measure how often physical keys arrive this closely or [what Excel does](excel-questions/calculate-both-copies.md#can-a-sheet-command-displace-a-workbook-calculation).

## The workbook request disappears between runs

The [page](../../../apps/dna-calc-preview-worker/src/lib.rs#L159-L175) gives each step 64 evaluations. The [two commands](../../../crates/calc-skin-host/src/lib.rs#L2168-L2176) take different paths. Calculate Now [sets a flag](../../../crates/calc-host/src/recalc.rs#L376-L383) and gives the active calculation a step. Calculate Sheet [refuses if work is active](../../../crates/calc-host/src/session.rs#L3148-L3153), but accepts when work is only waiting. It [sets a sheet scope and the same flag](../../../crates/calc-host/src/session.rs#L3176-L3179). Starting a run [takes the flag](../../../crates/calc-host/src/recalc.rs#L214-L219) and [uses that scope](../../../crates/calc-host/src/recalc.rs#L248-L251).

| Action | Sheet steps left | Workbook waiting | What ran |
|---|---:|---|---|
| S · Calculate Sheet | 1 | No | 64 sheet formulas |
| F · Calculate Now | 0 | Yes | Last formula of the first run |
| S · Calculate Sheet | 1 | **No** | 64 sheet formulas again |
| a · Advance | 0 | No | Last formula of the second run. Idle. |

Both sheet runs reported `Complete`, with zero refusals. With 129 formulas the third request instead arrived while the sheet was still running. It was explicitly refused and the workbook ran. One extra step before the third request brought the fault back. Waiting one more step gave 52.

## Check coverage separately from progress

[TLC](cases/SheetRequests.tla) found `S F S a` with a two-step sheet. In the model each accepted request takes one step, the workbook needs one step, and the driver continues when there is work. With one to four steps per sheet, all 97 reachable states passed the progress check. Six of 20 distinct completed histories omitted the workbook run. Keeping its request pending independently passed both checks in 103 states. That is a model comparison only.

The native page worker matched all 20 histories at both ends of each size band, from 1 through 256 formulas. In 40 trials, 12 copied the stale value, eight refused the last sheet request and still calculated 52, and 20 ran all three commands. [Lean](cases/RequestBalance.lean#L55-L86) proves the timing rule for any positive sheet cost in this model: the final sheet request takes the workbook's place exactly when the first sheet has just finished and the workbook has yet to start. For a sheet needing five steps, for example, the two gaps must total three extra steps. Either gap can be zero.

On `b75e48f14` I tested the rule beyond TLC's bound. For five through eight steps I split the predicted gap between the two pauses in all possible ways, then tried totals one step shorter and longer. At the low and high ends of each size band, 257 through 512 formulas, all 132 trials matched. Arriving early caused 36 refusals. Arriving exactly between runs saved 40 in all 44 trials. Arriving late gave 52 in all 52 trials.

In 448 further trials per build, 384 included Calculate Now. **56 of those saved 40**, including 28 after Undo and Redo and 24 with a switch to another workbook and back. Those groups overlap. In 16 more trials the workbook did not run but the final command calculated the sheet containing B1 itself, giving 52. The 64 controls with no workbook request correctly kept the old value. Checked the formulas and numbers in the XLSX parts, including the pasted constants. All 488 files matched part for part across the two builds.

## Reproduce the failure

The [worksheet case](cases/entry.rs#L3741-L3830) failed only at its final comparison on clean isolated Linux builds of `14122ed4d983e009d7ddba75a954e28010b0b208` and `b75e48f14ab3309fc0eaa9afaf08dfaa4b19837e`, before and after the [two-copy repair](https://github.com/DnaCalc/DnaCalc/commit/19a9f2394aaf637b15cd93aec986d7f4d7a8116c). This tests Classic's workbook connection natively, without a browser or live Excel.

```sh
bash docs/reviews/codex/cases/entry.sh calculate_other_sheet target/sheet-requests
```

From the repository root, use Lean 4.29.1, Java 21 and TLC 2.19. The first TLC command should report `Invariant Covered is violated`. Run the next two separately to check progress alone and then the alternative.

```bash
lean -DwarningAsError=true docs/reviews/codex/cases/RequestBalance.lean
mkdir -p target/sheet-model
cp docs/reviews/codex/cases/SheetRequests.{tla,cfg} target/sheet-model/
cd target/sheet-model
jar=${TLA2TOOLS_JAR:-/usr/local/share/tla2tools.jar}
java -cp "$jar" tlc2.TLC -workers 1 SheetRequests.tla
sed '/^INVARIANT/d' SheetRequests.cfg > Progress.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Progress.cfg -dump orders SheetRequests.tla
sed 's/KeepWaiting = FALSE/KeepWaiting = TRUE/' SheetRequests.cfg > Keep.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Keep.cfg SheetRequests.tla
```
