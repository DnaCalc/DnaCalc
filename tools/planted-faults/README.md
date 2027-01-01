# Planted faults

Each patch here puts back a fault that was found and repaired, to measure whether a fuzzer would find it
today: the workbook fuzzer (docs/design/workbook-fuzzer.md) with the patches in this folder, the function fuzzer
(docs/design/function-fuzzer.md) with those in `functions`. **A patch is never applied to the sources.**
`cargo xtask planted-faults run` applies one at a time to a copy of the committed sources under
`target/planted-faults/tree`, builds the fuzzer there and runs it.

```
cargo xtask planted-faults list
cargo xtask planted-faults run [--cover] [--seconds 120] [--jobs 4] [--seed 1 --seed 2] [<fault>...]
cargo xtask planted-faults run --functions [--visits 10] [<fault>...]
```

Without names it takes all of its kind. Each workbook fault gives one of three outcomes for each seed, printed and added to
`target/planted-faults/results.jsonl` with the seconds and the number of worker processes:

| Outcome | Means | What to improve |
|---|---|---|
| found | A finding of the run fails with the patch and holds without it | |
| reached, not noticed | A case came to the faulty code, and no property failed | The properties, or how often it is reached |
| never reached | No case came to it | How cases are made |

A miss in a short run says little about a fault that took hours to find the first time. Compare changes to the
fuzzer over several seeds, with the same seconds and workers.

`--commit` measures the fuzzer of another commit than the one checked out, and `--patches` takes the patches from another
folder. Together they compare the fuzzer before and after a change with faults that whoever changed it has not seen.

The engine scenarios named `fuzz-*` were made from faults since repaired, so the copy leaves them out. Any other start
case that shows the fault by itself is set aside for its runs. `known.tsv` is empty in the copy.

For a function fault the build without the patch answers for Excel (`fuzz smart run --against`), so any difference
it finds is the fault. The functions of the patch are visited up to ten times, and the result names the visit that
found it. This needs Linux, and about five minutes of building for each fault.

## Adding one

A patch is a unified diff against today's code with two lines before it, `Bead:` and `Fault:` (what goes wrong, in one
sentence). One for the function fuzzer also has `Functions:`, the names to visit. Change as little as brings the fault back, and see a test of the repair
fail with it: a patch that does nothing would count as a miss of the fuzzer. Where the faulty code makes a difference,
add the line `PLANTED_FAULT_REACHED!();`. In the copy it becomes code that notes that a case came there.

When the code around it changes a patch may no longer fit. `run` says so, and it has to be written again.

## Results

**Workbook fuzzer, 23 December 2026**, commit 0a5685d32, without `--cover`, 4 workers, seeds 1 and 2, up to 120 seconds
each: 8 of 23 found, 5 of them with both seeds.

| Fault | Seed 1 | Seed 2 |
|---|---|---|
| automatic-again-keeps-the-cancellation | found, 39 s | found, 37 s |
| opened-spill-loses-its-last-row | found, 52 s | found, 50 s |
| opened-spill-lost-on-insert | found, 55 s | found, 51 s |
| table-grows-only-when-calculated | found, 70 s | found, 56 s |
| spill-stays-after-its-formula | found, 74 s | found, 82 s |
| invalid-readers-forgotten | found, 92 s | reached |
| entry-into-an-opened-spill | reached | found, 94 s |
| blank-beside-a-volatile-array | reached | found, 104 s |
| changed-table-not-followed, sheet-back-without-its-spill, span-of-one-sheet-kept, threads-skip-released-formulas, undone-macro-without-values | reached | reached |
| part-of-an-array-not-filled, lost-name-makes-an-ordinary-formula | reached | never reached |
| deleted-sheet-and-cell-unread, displayed-precision-keeps-old-rounding, merge-lets-a-spill-through, own-table-not-in-the-key, released-reader-not-waited-for, resized-table-waits, shared-edge-dropped, unmet-work-hidden | never reached | never reached |

A test or a stored case of the repair fails with every missed patch except threads-skip-released-formulas, so those
faults are there. That one depends on the timing of threads and is not proven. What the misses say:

- Eight faults are never reached in 2 x 2 minutes. They need several rare things at once: a table resized under manual
  calculation, a second table with the same column, precision as displayed with a changed format, a merge over a spill.
- `span-of-one-sheet-kept`, `deleted-sheet-and-cell-unread`, `part-of-an-array-not-filled` and `resized-table-waits` were
  found by asking Excel. They are expected misses: every route through DNA Calc agrees on the wrong answer.
- `released-reader-not-waited-for` and `threads-skip-released-formulas` took a run of hours the first time.

**Workbook fuzzer again, 23 December 2026**, commit 35a376366, after its cases and checks were improved on these faults,
same seconds, seeds and workers: 12 of 23 found, 10 of them with both seeds.

| Fault | Seed 1 | Seed 2 | Before |
|---|---|---|---|
| sheet-back-without-its-spill | found, 25 s | found, 31 s | reached |
| automatic-again-keeps-the-cancellation | found, 42 s | found, 51 s | found |
| opened-spill-lost-on-insert | found, 42 s | found, 48 s | found |
| merge-lets-a-spill-through | found, 47 s | found, 42 s | never reached |
| resized-table-waits | found, 49 s | found, 65 s | never reached |
| displayed-precision-keeps-old-rounding | found, 53 s | found, 57 s | never reached |
| blank-beside-a-volatile-array | found, 56 s | found, 55 s | found with one seed |
| deleted-sheet-and-cell-unread | found, 71 s | found, 87 s | never reached |
| shared-edge-dropped | found, 110 s | found, 72 s | never reached |
| invalid-readers-forgotten | found, 118 s | found, 92 s | found with one seed |
| spill-stays-after-its-formula | found, 94 s | reached | found |
| entry-into-an-opened-spill | reached | found, 117 s | found with one seed |
| table-grows-only-when-calculated | reached | reached | found |
| opened-spill-loses-its-last-row | reached | never reached | found |
| changed-table-not-followed, span-of-one-sheet-kept, undone-macro-without-values | reached | reached | reached |
| lost-name-makes-an-ordinary-formula, threads-skip-released-formulas | never reached | reached | reached |
| own-table-not-in-the-key, part-of-an-array-not-filled, released-reader-not-waited-for, unmet-work-hidden | never reached | never reached | never reached, but the second reached once |

- **Faults its author had not seen tell another story: 2 of 5 found before, the same 2 after.** The improvement taught the
  fuzzer these faults more than it made it better at finding others. The five stay out of this folder, so that they can
  measure the next change too.
- Two faults found before are now missed. More kinds of steps share the same two minutes.
- `changed-table-not-followed` cannot be seen through a session, because the host makes the engine anew after a table
  change. `own-table-not-in-the-key` probably cannot either, and `undone-macro-without-values` needs a case that runs a
  macro. The fuzzer has no step that hides rows.

**Workbook fuzzer, 24 December 2026**, commit 413156f58, with 56 kinds of steps of which each case takes a few, tall
columns and the properties `explained` and `kept`, same seconds, seeds and workers: 11 of 23 found, 8 of them with both
seeds.

| Fault | Seed 1 | Seed 2 | On 35a376366 |
|---|---|---|---|
| blank-beside-a-volatile-array | found, 29 s | found, 37 s | found |
| sheet-back-without-its-spill | found, 48 s | found, 35 s | found |
| automatic-again-keeps-the-cancellation | found, 63 s | found, 60 s | found |
| displayed-precision-keeps-old-rounding | found, 68 s | found, 53 s | found |
| resized-table-waits | found, 110 s | found, 51 s | found |
| invalid-readers-forgotten | found, 60 s | found, 103 s | found |
| opened-spill-lost-on-insert | found, 85 s | found, 85 s | found |
| merge-lets-a-spill-through | found, 91 s | found, 91 s | found |
| shared-edge-dropped | reached | found, 36 s | found |
| table-grows-only-when-calculated | never reached | found, 92 s | reached |
| opened-spill-loses-its-last-row | never reached | found, 107 s | one seed reached |
| entry-into-an-opened-spill, spill-stays-after-its-formula | reached | reached | found with one seed |
| changed-table-not-followed, own-table-not-in-the-key, span-of-one-sheet-kept, threads-skip-released-formulas, undone-macro-without-values | reached | reached | missed |
| lost-name-makes-an-ordinary-formula, part-of-an-array-not-filled | reached | never reached | missed |
| deleted-sheet-and-cell-unread | never reached | never reached | found |
| released-reader-not-waited-for, unmet-work-hidden | never reached | never reached | missed |

- **Of the 5 faults its author had not seen it finds 3 now, 2 before.** The new one, with one seed of two, needs a kind of
  step the fuzzer did not have. The other two are now reached with both seeds and not noticed.
- Of all 28, 14 are found, as on 35a376366. What the wider choice of steps won in some places it lost in others: each
  kind gets less of the same two minutes. A longer run may tell another story; this one does not show it.
- Of the 14 missed, 11 are reached with at least one seed. So noticing is now the weaker part, more than reaching.

**Workbook fuzzer, 25 December 2026**, commit 32ea796c3b, after its checks were strengthened (every cell after every step
under manual calculation, formula texts by a second reader, a reason for every refusal, no circle where there is none) and
its steps aimed at cells that formulas read, same seconds, seeds and workers: **16 of 21 found**, 13 of them with both
seeds. On 413156f58 it was 10 of these 21. Two of the 23 are left out: `changed-table-not-followed` cannot be seen through
a session, and `automatic-again-keeps-the-cancellation` shows only after a person's Cancel, which the fuzzer has no step
for since the engine changed.

| Fault | Seed 1 | Seed 2 |
|---|---|---|
| sheet-back-without-its-spill | 21 s | 21 s |
| span-of-one-sheet-kept | 24 s | 25 s |
| blank-beside-a-volatile-array | 27 s | 27 s |
| spill-stays-after-its-formula | 27 s | 27 s |
| invalid-readers-forgotten | 29 s | 29 s |
| displayed-precision-keeps-old-rounding | 32 s | 32 s |
| part-of-an-array-not-filled | 34 s | 34 s |
| resized-table-waits | 86 s | 46 s |
| merge-lets-a-spill-through | 61 s | 48 s |
| shared-edge-dropped | 69 s | 67 s |
| opened-spill-lost-on-insert | 94 s | 109 s |
| lost-name-makes-an-ordinary-formula | 110 s | 103 s |
| table-grows-only-when-calculated | 122 s | 118 s |
| entry-into-an-opened-spill | 33 s | reached |
| deleted-sheet-and-cell-unread | 86 s | reached |
| opened-spill-loses-its-last-row | 97 s | never reached |
| own-table-not-in-the-key, threads-skip-released-formulas, undone-macro-without-values | reached | reached |
| released-reader-not-waited-for, unmet-work-hidden | never reached | never reached |

- **The checks were improved on these very faults**, so 16 says that known faults stay found, not how many unknown ones it
  would find. On 8 faults its author has not seen it finds 5 (4 with both seeds), 413156f58 finds 4 (2 with both): a small
  gain, in which chance plays a part. Two of those 8 are never reached and need another kind of step or view.
- **"Both seeds" said less than it seemed**, in this and all earlier tables: with 4 workers seeds 1 and 2 shared three
  worker seeds. Since the commit after this one they share none.
- **`undone-macro-without-values` is found since 161e0d2b20**, after 39 s and 35 s; the other faults were not run again. Its
  check had been comparing with the workbook as built, where nothing is out of date, so it could never see the fault. A
  case made by hand, run on a build with the fault, showed that in a minute. Corrected, the check also found two real
  faults: undoing a macro under manual calculation left cells of a newer spill, or #SPILL! where a value was.

**Function fuzzer, 23 December 2026**, commit 0a5685d32, up to 10 visits: 7 of 10 found, 6 of them in the first visit.

| Fault | Result |
|---|---|
| days-past-years-miss-february | visit 1, `=DATEDIF(2,43160,"YD")` |
| equal-values-rank-in-the-middle | visit 1, `=PERCENTRANK.INC(B1:B2,0)` of 0 and 0 |
| largest-to-fifteen-digits | visit 1, DMAX of 999999999999999.6 and 1000000000000000.3 |
| left-out-significance-is-zero | visit 1, `=CEILING.MATH(1,)` |
| no-days-from-a-holiday | visit 1, `=WORKDAY(1,"0",{-637})` |
| no-fraction-format-with-a-point | visit 1, `=TEXT(,"./Z2,_-")` |
| sharp-season-not-found | visit 10, FORECAST.ETS.SEASONALITY of 21 values |
| left-out-data-counts-as-none | never reached |
| narrow-range-loses-its-digits | never reached |
| sum-range-past-the-last-column | never reached |

The three misses are there: a case written by hand gets another answer from each of the builds. No visit left out the
data or the bins of FREQUENCY, tried narrow ranges among hundreds of millions of trials in BINOM.DIST.RANGE, or put a sum
range at the sheet's last column. More visits did not help with these; they need another way of making cases.

The function fuzzer got those ways in 6c6b654d7. Its owner then ran the four faults that were missed or found late, and
all four are found in the first visit; the other six, run again at about the same commit, are too. As these faults are
what it was improved on, the ten no longer measure it fairly; the next measurement needs faults its owner has not seen.

**Two patches refreshed, 25 December 2026** (session.rs had changed around them), run again for two minutes with seed 1:
`undone-macro-without-values` is found after 31 s. `automatic-again-keeps-the-cancellation` is not reached, as before,
since the fuzzer has no step for a person's Cancel; the calc-host test
`automatic_calculation_chosen_again_calculates_what_was_cancelled` fails with it.

**The tests against the planted faults, 1 January 2027.** Each of these four faults now fails a test of the quick group:

| Fault | Test |
|---|---|
| released-reader-not-waited-for | calc-host `threads::a_formula_released_from_waiting_is_calculated_before_its_readers` |
| table-grows-only-when-calculated | calc-host `manual_calculation::a_table_grows_for_a_header_formula_while_the_workbook_calculates` |
| lost-name-makes-an-ordinary-formula | calc-host `round_trip::dc_v3ikr_35__a_name_that_lost_its_sheet_makes_the_formula_its_area_did` |
| sheet-back-without-its-spill | calc-host `round_trip::dc_v3ikr_37__undoing_a_deletion_under_manual_calculation_brings_the_values_back` |

- **`threads-skip-released-formulas` no longer shows by itself.** The repair of released-reader-not-waited-for came after
  it: a formula taken too early now waits for the released one and is evaluated again. About 6,000 random workbooks of 3
  to 8 formulas gave the same values and the same circular references on one thread and on four with the fault in place.
  With both faults in place the stored case `circular-reference-on-threads` fails again on four threads, and the first
  test above holds that workbook. So a fuzzer that misses this fault has missed nothing.
- **Seven patches fit today's code again**, and with each something fails: `automatic-again-keeps-the-cancellation`
  (`automatic_calculation_chosen_again_calculates_what_was_cancelled`), `displayed-precision-keeps-old-rounding`
  (`dc_c9oeh__precision_as_displayed_follows_the_format_and_the_save`), `merge-lets-a-spill-through`
  (`dc_0hs9q__an_imported_merge_blocks_a_spill`), `opened-spill-lost-on-insert`
  (`dc_v3ikr_32__a_spill_under_manual_calculation_after_an_entry_and_a_deleted_row`), `undone-macro-without-values`
  (`dc_v3ikr_40__undoing_a_macro_under_manual_calculation_brings_the_values_back`), `unmet-work-hidden` (calc-engine
  `g2__work_left_outside_the_scope_is_reported_until_it_is_done`) and `invalid-readers-forgotten` (the stored case
  `manual-entry-keeps-readers`).
- **`resized-table-waits` is not written again.** Leaving out the line it left out changes no test and no stored case,
  because every formula that an edit enters under manual calculation is now calculated in `edit_with_history`. It needs
  another way to bring the fault back.
