# Save can keep 65 old counts after a name or filter changes

**Save during calculation can write a new name or filter with the old results.** A reader that takes the saved numbers without calculating gets 11 after a name change or 40 after a filter, instead of 29. When calculation finishes, the open workbook shows 29 and reports no unsaved changes. Reopening in DNA Calc and letting it calculate gives 29. **Wait for calculation to finish before saving, or save again afterward.**

## One name edit and one save suffice

1. In Automatic, put 11 in Sheet1!A1, 29 in A2 and 7 in C1. Define the workbook name `Birds` as `=Sheet1!$A$1`. Enter `=Birds` in B1:B65. Let all 65 show 11. Save as `Survey.xlsx` and reopen.
2. In Name Manager change only **Refers to** to `=Sheet1!$A$2`. Save after the first calculation step, before the second. The [native case](cases/entry.rs#L4129-L4242) puts Save there without racing the clock. It does not cancel the calculation.
3. Compare the first saved file with a second save after calculation finishes. Also try changing C1 to 13 before step 2. No formula reads C1. The longer trials include putting 7 back before the name edit.

| Before changing the name | Save during calculation, B1:B65 | Save after calculation, B1:B65 |
|---|---|---|
| Leave C1 at 7 | **65 copies of 11** | 65 copies of 29 |
| Change C1 to 13 | No saved results | 65 copies of 29 |
| Change C1 to 13, then back to 7 | **65 copies of 11** | 65 copies of 29 |

In all three first saves `xl/workbook.xml` defines `Birds` as `Sheet1!$A$2`. In the two wrong files `xl/worksheets/sheet1.xml` is byte for byte the opening sheet. Each formula still has `<v>11</v>`. Neither the formulas nor the workbook ask for another calculation. Changing A1 to 29 instead of redirecting the name leaves the results absent while work remains, just like the C1 control.

## A filter saves 40 for the visible 29

1. In a fresh workbook put `Bird` and `Seen` in D1:E1, `Robin` and 11 in D2:E2, `Wren` and 29 in D3:E3. Turn on Filter for D1:E3. Put 7 in C1 and fill B1:B65 with `=SUBTOTAL(9,E$2:E$3)`. Save and reopen with all the subtotals at 40.
2. Select only Wren in the Bird filter. [Save between the same two calculation steps](cases/entry.rs#L4135-L4242). The file hides row 2 but still has **65 copies of 40**. After calculation all 65 give 29. Save again and the file has 29 too.
3. Change C1 to 13 before filtering. The first save now omits all 65 pending results. No formula reads C1.

This needs no defined name. The [filter](../../../crates/calc-skin-host/src/batch.rs#L2490-L2497) and [Hide Rows](../../../crates/calc-skin-host/src/batch.rs#L1891-L1901) change which rows count without changing a cell. The writer updates [row visibility](../../../crates/calc-doc/src/save/author.rs#L1485-L1498) and [filter criteria](../../../crates/calc-doc/src/save/author.rs#L1579-L1600) separately from the cell values. The sheet XML changes here, yet the same comparison below misses the old results.

I reused the [model](cases/NameSave.tla)'s 72 save states without cancellation. Here the name edit stands for filtering or hiding a row, the old result is 40, and the direct cell edit changes 11 to zero. I tested `SUBTOTAL` 9 and 109 on a filtered range and a filtered table, and 109 with a manually hidden row. The larger trials used A1:B3 for the data, G1 for the unrelated edit and D5 downward for the formulas, so hiding row 2 hid no formula.

All 360 trials on each of three clean builds matched that prediction. Of 200 saves with work pending, **100 kept 15,410 old results** and 100 omitted all 15,410. All 160 completed first saves and all 360 second saves wrote 29. I checked 100,080 formulas, 540 hidden rows and 432 filter conditions in 720 files per build. The stale results had no recalculation mark. Reopening any first save in DNA Calc and calculating gave 29.

Both runnable cases failed only at the final comparison on `6bdd55688fe36fdfb8aad325a67e9f99c4a26cb6`, `ca22b188c31ef37bfdda793101b8c01c9636063f` and `994d53f857e8f04a95ef4fd18670c99a67e3dc9f`. All 720 files matched part for part across builds.

## The writer checks changed results but misses results to remove

[Name Manager](../../../apps/dna-kit/src/name_manager.rs#L189-L196) sends a change to a definition. It does not edit the cells. The [window](../../../crates/calc-skin-host/src/lib.rs#L3224) allows 64 evaluations per step. With 64 copies all results were current after the edit. With 65 copies all 65 were still marked stale. The [desktop Save](../../../apps/dna-calc-desktop/src/app/files.rs#L217-L225) and [Save Copy](../../../crates/calc-skin-host/src/lib.rs#L2986-L3004) both reached the same fault.

In Automatic the [session](../../../crates/calc-host/src/session.rs#L2078-L2091) selects `CurrentCalculatedOnly`. The [save contract](../../../crates/calc-host/src/save.rs#L216-L229) says to keep calculated results only while their inputs still stand. [The host](../../../crates/calc-host/src/save.rs#L497-L530) skips the stale calculated results. The [document writer](../../../crates/calc-doc/src/save/author.rs#L600-L632) compares the supplied values against the file, but there are no new B values to compare. No cell input changed either. It [skips the sheet rewrite](../../../crates/calc-doc/src/save/author.rs#L737-L747) while [writing the changed name](../../../crates/calc-doc/src/save/author.rs#L1114-L1122). The [save command](../../../crates/calc-skin-host/src/file.rs#L199-L214) records success.

An opening value that the save policy now omits needs a sheet rewrite too. Compare both directions, preserving the separate rules for Manual and for formulas that DNA Calc cannot calculate. Both [the existing Manual test](../../../crates/calc-host/tests/round_trip.rs#L6080-L6120) and [the array rule](../../../crates/calc-doc/src/save/author.rs#L1094-L1107) matter here. In [set 33](excel-questions/saving-birds.md), Excel calculated the omitted results when it opened the file. In Automatic it always finished before saving. In Manual without calculation before saving, both programs kept the old values and marked them for recalculation.

## TLC found a two-command counterexample

The [model](cases/NameSave.tla) starts after opening. It models one group of identical scalar formulas, published together, with 64 evaluations per turn. `Current` permits a current answer or no saved value. `Ends` checks that the modeled commands reach a save if enabled steps continue. Neither property proves that the application as a whole terminates.

| Step | Name points at | Live results | Saved results |
|---|---|---|---|
| Open | A1 | 11 | 11 |
| Change name, one turn | A2 | Stale | No save yet |
| Save now | A2 | Stale | **11** |

TLC chose 65 readers, no cancellation and no other change. Progress passed in 232 states. Treating missing results as a change in the model passed both checks in 232 states. It is a comparison model, not a product repair.

I replayed all 112 distinct save states twice, with ordinary Save and Save Copy. They cover 63, 64, 65, 127, 128, 129, 192 and 193 readers, each possible number of turns, and cancellation or continued calculation while work remains. Each build gave these results:

| What the file held | Files | Formula cells |
|---|---:|---:|
| Old 11, with no recalculation mark | 80 | 12,328 |
| No cached result | 80 | 12,328 |
| Current 29 | 64 | 7,688 |

Of the 80 stale files, 40 preceded the next turn and 40 followed cancellation. I checked 224 definitions, 672 inputs and 32,344 formulas in the XML. All 112 Save and Save Copy pairs matched part for part. All 32,344 cells gave a calculated 29 after a normal DNA Calc reopen and again after full calculation. The first file's 11 was a **file value**, never a new calculation.

## Run the case

The [name case](cases/entry.rs#L4129-L4242) failed only the last assertion on clean isolated `09f552d05dfb1ce41bbd5983189bebf45d8a33b1`, as on `4c5e411b39b3e4ac73f3bf9e631476f7b9931a62` and `f7031548632473d32cd1da1a530d0678d52892ef`. All three builds matched the model in every trial and gave the same file parts. The case failed again on `81fa57ced482221a5e0a4117adaa0d7b175aec0a` with the same libraries. This was native Linux, using the workbook commands and the desktop save path with an in-memory file. No browser, physical keys or live Excel.

From the repository root with Bash, Rust and jq, run either case. Each failure shows `[0, 65]` old results rather than `[0, 0]`:

```sh
bash docs/reviews/codex/cases/entry.sh saving_birds target/name-save
bash docs/reviews/codex/cases/entry.sh saving_subtotals target/name-save
```

With TLC 2.19, the first run should report `Invariant Current is violated`. The second checks progress and writes the states. Count distinct assignments: the dump listed each twice here. The last run checks both properties with the proposed rule.

```sh
mkdir -p target/name-save-model
cp docs/reviews/codex/cases/NameSave.{cfg,tla} target/name-save-model/
cd target/name-save-model
tlc -workers 1 NameSave
sed '/^INVARIANT/d' NameSave.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths NameSave
sed 's/DropMissing = FALSE/DropMissing = TRUE/' NameSave.cfg > Drop.cfg
tlc -workers 1 -config Drop.cfg NameSave
```
