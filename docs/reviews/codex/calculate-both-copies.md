# Three Calculate Now commands run twice in the active workbook

**The two copies now agree.** [The repair](../codex-answers.md#calculate-both-copiesmd) combines repeated requests in both copies. On `b75e48f14` both showed 500 without a pause and 600 with pauses. All 100 pairs agreed, including 20 with joined requests. The original comparison below expects three runs each, so it still fails on the joined count. Use `cargo test -p calc-skin-host --test reviewed_results calculate_both_copies` for the chosen policy. [A sheet-only command can still displace a workbook calculation](calculate-other-sheet.md).

## Before the repair

**Two identical workbooks start at 300. After three Calculate Now commands, the one on screen shows 500 and the other shows 600.** Switch which one is on screen and the difference follows it. Paste Values keeps the 500 through saving and reopening. Waiting for each calculation to finish before asking again gave 600 in both.

## One cell counts the calculations

1. In a blank workbook enable iteration, with 100 iterations and maximum change 0.5. Enter `=A1+1` in A1. Each pass adds one, so the change never falls below 0.5. Save and open the same bytes as `Finch.xlsx` and `Robin.xlsx` in one window.
2. Choose Manual, calculate once and wait. Both copies now show 300 in the [runnable case](cases/entry.rs#L3644-L3739). The comparison starts here. There are no more edits until the copy.
3. Send three separate [Calculate Now commands](../../../apps/dna-skin-runtime/src/edits.rs#L133) through Classic's workbook connection. Wait for the reply to each request, but allow no extra calculation step between them. Then let all work finish. Each of the three request numbers gets its own successful reply.
4. Copy A1 in the active workbook and paste just the value in B1. Save, reopen and check B1. Saving can calculate A1 again, so B1 records the number from step 3.

| Timing | Active | Finch A1 | Robin A1 | Reopened B1 in active copy |
|---|---|---:|---:|---:|
| Wait after each | Either | 600 | 600 | 600 |
| No extra steps | Finch | **500** | 600 | **500** |
| No extra steps | Robin | 600 | **500** | **500** |

This tests the commands after they reach DNA Calc. It does not establish how often physical key presses arrive this closely or [what Excel does](excel-questions/calculate-both-copies.md). The difference is internal: **the same application commands should affect both copies equally**, even if there were a rule to combine requests. [The contract](../../architecture/RECALC_CONTRACT.md#31-command-calc-host-normalizes-engine-executes) distinguishes an accepted calculation from a duplicate. The case neither retries a request nor cancels or replaces a calculation.

## The active workbook remembers only one waiting request

The [workbook connection](../../../crates/calc-skin-host/src/lib.rs#L2487-L2504) sends the command to every open workbook. It [finishes each other workbook](../../../crates/calc-host/src/runtime/exec.rs#L218-L231) before returning. The active workbook [sets a flag](../../../crates/calc-host/src/recalc.rs#L376-L383) and [runs one step](../../../crates/calc-host/src/session.rs#L2898-L2902). It [takes the flag only when starting work](../../../crates/calc-host/src/recalc.rs#L213-L220). With the [interactive budget](../../../crates/calc-skin-host/src/lib.rs#L3203) this formula needs two steps per calculation.

| Action in the active copy | What happens | Waiting | A1 after the last publication |
|---|---|---:|---:|
| Request 1 | Start the first calculation | No | 300 |
| Request 2 | Finish the first, leaving a request waiting | Yes | 400 |
| Request 3 | Set the already set flag and start the second | No | 400 |
| One more step | Finish the second. Nothing remains to start a third. | No | 500 |

The active copy recorded two calculation IDs and the other recorded three. Every ID had a terminal receipt. The iterative example reached its limit: its receipt says `Incomplete`, with one calculated but uncertified result and no refusal. The result came from calculation, not a file cache. **No hang or worker race is needed.**

The difference also appeared with iteration off. Fill 65 cells with `=ROW()+0*RAND()` so they recalculate without changing their answers. With three consecutive requests the active book recorded two runs and the other recorded three, all `Complete`. With 64 cells both recorded three. The numbers alone cannot detect this. Across 100 paired trials in the native [page worker](../../../apps/dna-calc-preview-worker/src/lib.rs#L159-L180), 20 lost one calculation: four with iteration, four with 65 formulas and twelve with 129. Swapped the active copy, tried Manual and Automatic, sent two or three requests and varied the gaps. No loss with two requests or with a wait for completion every time.

## Finishing and doing all the work are separate checks

With one to four steps per run, [TLA+](cases/Requests.tla) found the two-step example above. The driver eventually reached idle in every case under the model's fairness assumption, yet **10 of 40** complete three-request sequences lost a calculation. The worksheet agreed with all 40 predictions. A counter instead of a flag passed both checks in 264 states. That comparison changes only the model.

[Lean](cases/RequestBalance.lean) proves that an advance preserves the number of runs already finished, active or waiting. In the flag model a new request adds nothing to that total exactly when one is already waiting. With a counter it always adds one. Once arrivals stop, each non-idle advance removes one remaining step. These statements assume a fixed positive cost and no edits, outside waits, cancellations or failures. They are proofs about the model, not the Rust implementation.

In a further 294 distinct trials of four to nine requests, Lean predicted both the admission count and the number of extra steps required to finish. Measured the cost of one request first. Used budgets of 1, 4, 64 and unlimited. Of 1,911 requests, 388 had no separate calculation, in 143 trials. All final values agreed with the admitted runs. The longest shortfall was seven of nine.

## Run the checks

Run from the repository root. The Rust case should fail at its final comparison on the affected build. Checked on clean isolated Linux builds of `51c463445` and `644f7267b0fbec9a5f83f87bd3e5bc3fbd13898b`. No browser or live Excel run.

```sh
bash docs/reviews/codex/cases/entry.sh calculate_both_copies target/calculate-both
```

With Lean 4.29.1, Java 21 and TLC 2.19, the first TLC run should report `Invariant Accounted is violated` for `F F F a` (three requests and one advance). Run the other two separately to check progress alone, then both properties with a count.

```bash
lean -DwarningAsError=true docs/reviews/codex/cases/RequestBalance.lean
mkdir -p target/request-model
cp docs/reviews/codex/cases/Requests.{cfg,tla} target/request-model/
cd target/request-model
jar=${TLA2TOOLS_JAR:-/usr/local/share/tla2tools.jar}
java -cp "$jar" tlc2.TLC -workers 1 Requests.tla
sed '/^INVARIANT/d' Requests.cfg > Finish.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Finish.cfg -dump orders Requests.tla
sed 's/CountAll = FALSE/CountAll = TRUE/' Requests.cfg > CountAll.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config CountAll.cfg Requests.tla
```
