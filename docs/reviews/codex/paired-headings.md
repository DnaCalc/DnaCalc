# One paste across two tables changes which birds count

**Paste three headings and a total changes from 40 to 58.** No count moved. The same SUM in an ordinary cell still gives 40. A defined name, a spilling formula and a fixed array all switch from B2 to C2. Change B2 and save. They still give 58 instead of 84 on reopening. **Pasting into one table at a time preserved the references.**

## Change just the headings

1. Enter `Robin`, `Robin`, `Finch` in A1:C1 and 11, 29, 47 in A2:C2. Create two tables with headers, first `Woods` over A1:A2 and then `Marsh` over B1:C2.
2. Enter `=SUM(Woods[Robin],Marsh[Robin])` in G1. Define the workbook name `Flock` with the same formula. Enter `=Flock` in G2 and `=A2+B2` in G3. All three give 40.
3. For the array comparisons enter `=SUM(Woods[Robin],Marsh[Robin])+{0;1}` in G4 and let it spill. Enter the same formula in G6:G7 as a fixed array. Both give 40 and 41. These formulas do not use `Flock`.
4. Paste `Wren`, `Finch`, `Robin` as one tab-separated row of plain text starting at A1. Undo, then redo. In a second copy paste A1 separately before B1:C1.
5. Change B2 to 73, calculate in full, save and reopen.

| One paste | G1 and G3 | G2 | G4:G5 and G6:G7 |
|---|---:|---:|---:|
| Start or Undo | 40 | 40 | 40, 41 |
| Paste or Redo | 40 | **58** | **58, 59** |
| Edit B2 and reopen | 84 | **58** | **58, 59** |
| Same edit after separate pastes | 84 | 84 | 84, 85 |

G1 now reads `Woods[Wren]` and `Marsh[Finch]`. The name and arrays read `Woods[Wren]` and **`Marsh[Robin]`**, now the 47 in C2. The incorrect result follows the saved formula. The field positions, ordinary SUM, direct addition and separate pastes agree on which counts to use. This needs no unusual spelling, spaces or table resize. [Excel for Windows question](excel-questions/paired-headings.md)

## What exposed the failure

I started with a property: changing a label must keep a reference on its original field, even when two counts initially agree. **The one-table search passed.** TLC generated 1,440 four-command histories. I checked the field IDs, values, rules and saves. I corrected an assumption about Undo: [automatic table growth has its own history entry](../../../crates/calc-host/src/session.rs#L2201-L2209). The first Undo can leave the pasted values outside the table.

Reading how a paste visits several tables suggested trying two at once. **The native workbook failed before I wrote the two-table model.** I then used [TLA+](cases/PairHeadings.tla) to check the explanation, including when equal counts could conceal the switch. Seeing that the same code also skips array writes suggested the separate array test.

For the model, give each table two columns, `Robin` and `Finch`. Woods has 11 and 29, Marsh has 47 and 53. Both formulas add the first column of each. Exchange the headings in both tables at once. The ordinary sum stays at 58. With Woods created first the name gives **64** (11 + 53). With Marsh first it gives **76** (29 + 47). The first counterexample is just that paste, `P`.

For `AfterTie`, TLC chose Marsh first. Woods starts with 29 in both columns and Marsh with 53 in both. A result-only test misses the fault at the paste.

| TLC step | What the cell reads | What the name reads | Cell | Name |
|---|---|---|---:|---:|
| Start | A2 + C2 | A2 + C2 | 82 | 82 |
| `P` exchange both pairs | A2 + C2 | B2 + C2 | 82 | 82 |
| `E` change A2 to 73 | A2 + C2 | B2 + C2 | 126 | **82** |

I replayed all 120 orders of four distinct commands from `P`, `E`, exchange just the left or right pair, and save and reopen. I varied the creation order, starting counts and workbook or sheet scope. Each edit also went through Undo and Redo. Every run ended with full calculation and reopening.

* On each build all 51,456 calculated readings in 960 runs agreed with the model and controls. **All 768 runs containing `P` lost a reference.** Equal counts hid 240 at the paste. A later edit exposed 144 of those. In the end 672 sums were wrong and 96 still looked right. All 192 runs without `P` kept the reference.
* I checked 960 definitions, 1,920 tables, 3,840 headings, 3,840 inputs and 3,840 formulas with results per build. All 960 file pairs matched part for part. In four scratch copies I exchanged **only the definition of `Flock`** between single and separate pastes, leaving saved cell values alone. On rebuilding, all four outcomes reversed. The next edit followed the substituted definition.
* On `1036da549` I also removed names from the example. In 32 trials I varied one or two results, normal or fixed array entry, creation order, reopening before the paste and one or two pastes. All 12 array cases with one paste saved incorrect references, affecting 20 results. All 12 split controls and eight ordinary one-cell controls kept the intended fields. I checked 672 calculated readings and all 112 saved results.

## Only the first relevant change survives

The [plain-text clipboard](../../../apps/dna-kit/src/system_clipboard.rs#L211-L233) sends one change per cell in one batch. The [batch handler](../../../crates/calc-skin-host/src/batch.rs#L3492-L3498) calls `follow_edges`. It [visits each table](../../../crates/calc-host/src/tables.rs#L2876-L2898) and builds replacements from the original [cell or array](../../../crates/calc-host/src/tables.rs#L944-L974) and [name](../../../crates/calc-host/src/tables.rs#L1024-L1033) formulas.

Each table [puts its replacements before the previous ones](../../../crates/calc-host/src/tables.rs#L2963-L2976). `follow_in` [updates pending ordinary formulas, conditional formats and validation rules](../../../crates/calc-host/src/tables.rs#L3034-L3066). It skips `SetName` and `SetArray`. The [array](../../../crates/calc-doc-model/src/root.rs#L1166-L1183) and [name](../../../crates/calc-doc-model/src/root.rs#L1200-L1213) writes replace their targets in order. The first affected table's write lands last and still has the old references to later tables. Compare [how the range adjustment reads an already changed name](../../../crates/calc-host/src/tables.rs#L590-L600).

[Lean](cases/PairHeadings.lean) proved this last-write rule for any finite list of changes in the model. It then predicted three-table results **before** I ran that example. Put 11 and 12 in Woods, 29 and 31 in Marsh, 47 and 51 in Grove. The differences 1, 2 and 4 distinguish every combination of switched columns. With all three heading pairs exchanged, the correct 87 became **93, 92 or 90** depending on which table came first.

On `1036da549` I tried all six creation orders, seven nonempty sets of tables to change and seven nonempty sets to sum. **60 of 294 combinations** changed the name and the spill. Those were exactly the formulas referring to at least two changed tables. The ordinary formulas and all 294 split controls stayed correct. All 11,760 calculated readings agreed with the predictions. Checked 588 definitions, 504 inputs, 1,764 cell formulas and 2,352 saved results in 84 files, including 180 wrong results.

## Run the case

The [workbook case](cases/entry.rs#L4758-L4810) failed only its final comparison on an isolated clean build of master `1036da54941c7808add86440d21573079a0f0e2b` and the earlier `bb1909ac9` build. These are native Linux workbook commands. I did not drive the system clipboard or run live Excel.

```sh
bash docs/reviews/codex/cases/entry.sh paired_headings target/paired-headings
lean docs/reviews/codex/cases/PairHeadings.lean
mkdir -p target/paired-model
cp docs/reviews/codex/cases/PairHeadings.{cfg,tla} target/paired-model/
(cd target/paired-model && tlc -workers 1 PairHeadings.tla)
```

The [default configuration](cases/PairHeadings.cfg) should fail `Agrees`. Replace that invariant with `AfterTie` in the copy for the two-step trace. With `Compose = TRUE` and `INVARIANT SameFields Agrees AfterTie`, TLC checked all three properties and completion in 824 states. This changes the model only. Lean prints table order (0 Woods, 1 Marsh, 2 Grove), exchanged and referenced sets (bits 1, 2, 4), then the totals with and without updating pending writes.
