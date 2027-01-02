# A blank left by a shorter list blocks Reapply

**The filter is set to site 2. Site 2 now has 11 birds, but Reapply refuses and the visible count stays at 29.** Asking for the Site filter choices gives the same refusal. Save the shortened list, reopen it and choose Reapply again. That restores 11. Reopening alone leaves 29.

## The order of opening and editing matters

1. Enter `Site` and `Birds` in A1:B1, 11 and 29 in B2:B3, and 2 in D1. Enter `=SEQUENCE(D1,1,3-D1)` in A2. The formula fills A2:A3 with 1 and 2. In E1:G1 enter `=SUBTOTAL(109,B2:B3)`, `=COUNTBLANK(A2:A3)` and `=SUMIF(A2:A3,2,B2:B3)`.
2. Turn on Filter for A1:B3. Choose only 2 under Site. Row 2 disappears. Both counts are 29. Save as XLSX and reopen.
3. Change D1 to 1 and let calculation finish. A2 now holds 2 and A3 is blank. COUNTBLANK gives 1. SUMIF gives 11. The previous filter still shows row 3. Even Calculate Full leaves it that way, as it does in both controls.
4. Request the Site filter choices, then choose **Data > Reapply**. Each reports `AutoFilter cannot read unloaded data (dc-971p); nothing changed`. Reapply without asking for the choices first also fails.

| When the workbook was opened | Site choices | Visible row after Reapply | SUBTOTAL | SUMIF |
|---|---|---:|---:|---:|
| Never closed | 2 checked, blanks unchecked | 2 | 11 | 11 |
| Opened with two sites, then opened again with one | Same | 2 | 11 | 11 |
| Opened with two sites, then shortened | Refused | **3** | **29** | 11 |

SUBTOTAL adds the visible row correctly. **The failure is the refusal to update which row is visible.** The saved file keeps the filter for 2, A2 equal to 2, A3 empty, row 2 hidden, E1 equal to 29 and G1 equal to 11. This differs from [saving during calculation](saving-birds.md), where the visible rows were right but the saved numbers were stale. [Excel for Windows](excel-questions/filter-blank.md) and the repaired DNA Calc show row 2 and hide the blank row 3 on Reapply.

## The filter checks the old rectangle even when the cell is empty

This extends **dc-v3ikr.53**, already listed for [opening](../../../tools/workbook-cases/known.tsv#L16) and [reopening](../../../tools/workbook-cases/known.tsv#L47). The [earlier repair](https://github.com/DnaCalc/DnaCalc/commit/639061e41e517bfa9ada4b8143bb8fa4ce835ba5) accepts a spilled value when the sheet can display it. Here the formula has stopped filling the cell.

Both [Reapply](../../../crates/calc-host/src/filter.rs#L350-L357) and [reading the choices for a filtered column](../../../crates/calc-host/src/filter.rs#L1653-L1658) try the [same condition](../../../crates/calc-host/src/filter.rs#L1325-L1333). The [availability test](../../../crates/calc-doc-model/src/definitions.rs#L1660-L1671) includes cells inside the array rectangle from the file. [The filter](../../../crates/calc-host/src/filter.rs#L1463-L1470) then checks whether there is a [value to display](../../../crates/calc-host/src/project.rs#L143-L154). An empty cell has none.

At every refusal in the two-row trials, the old rectangle still covered A3. The sheet reported A3 as `Empty`, with no current spill owner and no unloaded cell record. The filter should distinguish this known blank from unavailable data. Keep the refusal for data that really could not be read. The [other filter comparisons](../../../crates/calc-host/src/filter.rs#L1345-L1374) use the same test. The example above only needs the ordinary list of values.

## The shortest counterexample takes three commands

The [TLA+ model](cases/FilterBlank.tla) starts with site 2 selected. Open means save and reopen, Edit switches D1 between 2 and 1, and Reapply tries to show the matching row. Only Reapply changes the subtotal. The model assumes completed calculations and a fixed two-row filter.

| Command | Height when opened | Current height | Visible count | Count for site 2 |
|---|---:|---:|---:|---:|
| Start | No file | 2 | 29 | 29 |
| Open | 2 | 2 | 29 | 29 |
| Edit | 2 | 1 | 29 | 11 |
| Reapply | 2 | 1 | **29** | **11** |

TLC first violates `FollowsSite` after Open, Edit, Reapply. It verified completion across 364 states. Treating the blank as known in the model passed both checks in 364 states. That changes only the model.

On `c3ee34ece` I replayed all 243 five-command histories for each of `=SEQUENCE(D1,1,3-D1)`, `=TAKE({1;2},-D1)` and `=FILTER({1;2},{1;2}>2-D1)`. Each gave 34 refusals in 405 Reapply attempts across 27 histories, and 142 refusals in 1,701 checks of the Site choices. All 7,837 calculated readings and 668 blanks per formula agreed with the model and inputs. Of the 729 final files, 39 ended on a refused Reapply. **All 39 saved 29 beside 11.** I checked the hidden rows, conditions, 2,187 inputs and 3,282 results in the files.

In 704 more trials per build I varied the height, one or two columns, the opening height, the selected site and how I started Filter. Starting from a single cell or selecting the whole list gave identical files in all 2,112 comparisons. The refusal occurred when a row inside the filter had a result on opening but was now empty. Of 1,408 Reapply attempts per build, 272 failed. All 272 succeeded after saving and reopening. I checked the height edits through Undo and Redo. All 2,816 pairs of files matched part for part between builds.

## Run the case

The [workbook test](cases/entry.rs#L4312-L4371) failed only its final comparison on clean isolated `c3ee34ece2141cf66a05fb1ac777f22a14202f32` and the earlier `8af20628793872ad8d9cc3b42ae6ce6ee3f24ffc` build. These were native Linux tests through the workbook commands, without a browser or live Excel.

```sh
bash docs/reviews/codex/cases/entry.sh reapply_shorter_list target/filter-blank
```

With TLC 2.19 on the path, run the first check separately from the other two. Expect `Invariant FollowsSite is violated` on the first. The second checks completion and writes the histories. The last treats a cleared cell as a known blank.

```sh
mkdir -p target/filter-model
cp docs/reviews/codex/cases/FilterBlank.{cfg,tla} target/filter-model/
cd target/filter-model
tlc -workers 1 FilterBlank
sed '/^INVARIANT/d' FilterBlank.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths FilterBlank
sed 's/KnownEmpty = FALSE/KnownEmpty = TRUE/' FilterBlank.cfg > Known.cfg
tlc -workers 1 -config Known.cfg FilterBlank
```
