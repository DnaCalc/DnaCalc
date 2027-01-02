# Pressing Enter on an unchanged formula changes 11 to 29

**Two cells in `Birds.xlsx` show `=Birds.xlsx!Robins` and give 11.** Click in the Formula Bar for just one and press Enter without typing. It now reads a different count. Change that count to 47, save and reopen. The two cells still show the same formula, but one gives **47** and the other **11**.

## A tab has the same name as the file

1. In `Birds.xlsx` enter 11 and 29 in Sheet1!A1:A2. Add a second tab called `Birds.xlsx`.
2. Define `Robins` for the workbook as `=Sheet1!$A$1`. Define `Robins` for the second tab alone as `=Sheet1!$A$2`. Sheet1 has no local `Robins`.
3. On Sheet1 enter `=Sheet1!Robins` in both B1 and C1. The Formula Bar now uses the file name in both. Select B1, click in the Formula Bar and press Enter. Leave C1 alone.

| On Sheet1 | B1 | C1 |
|---|---:|---:|
| Before Enter | 11 | 11 |
| Enter | **29** | 11 |
| Undo | 11 | 11 |
| Redo | **29** | 11 |
| Change A2 to 47, save, reopen and calculate in full | **47** | 11 |

Leaving the second tab named `Sheet2` kept both results at 11. Appending `+0` before Enter gave the same split as typing nothing. Appending `+1` gave 30 instead of 12. An unchanged reference should still follow A1, even when the edit changes the arithmetic around it.

In a separate saved copy the edited formula was `Birds.xlsx!Robins` and the untouched one was `[0]!Robins`. Both definitions were intact. The difference survives a fresh calculation because the formula itself changed.

## The displayed file name reads back as a tab

The [January 2 change](https://github.com/DnaCalc/DnaCalc/commit/192a08957cbc3cdc72faffa3c57ba15bc7290b41) correctly keeps the workbook reference when the named sheet has no local definition. That is what [Excel set 32](../codex-answers.md#names-that-differ-in-case-only-answered-on-2-january-2027-set-32) established for [Name Manager](name-qualifier.md). [Set 33](excel-questions/bar-name.md) then reproduced the silent change on Enter in Excel. DNA Calc now deliberately keeps `[0]!` in the Formula Bar in that case so that Enter preserves the reference.

The [display code](../../../crates/calc-host/src/shown.rs#L61-L70) turns `[0]!` into the [file name](../../../crates/calc-fml/src/reference/written.rs#L139-L158). On Enter the [unchanged-entry check](../../../crates/calc-host/src/session.rs#L3851-L3856) calls [as_shown](../../../crates/calc-host/src/shown.rs#L84-L98), which skips this formula because the displayed text contains neither `@` nor `[`. When the host [stores the formula](../../../crates/calc-host/src/session.rs#L4066-L4078), it [finds the tab first](../../../crates/calc-host/src/shown.rs#L46-L57). That tab has its own `Robins`, so the host leaves the tab reference in place.

Preserve what an existing reference means when presenting it for editing. Keeping the original on unchanged Enter alone would miss `+0`. Always favoring the file would prevent a reference to the tab's own name. [FORMULATEXT](formula-bar-text.md) has a separate display problem even with no second tab.

## Three commands redirect the reference

The [TLA+ model](cases/BarName.tla) starts with the workbook reference in place and a second tab called `Sheet2`. Its invariant is that B1 still gives 11. TLC found this shortest counterexample with A2 starting at 29:

| Command | B1 reads | B1 gives |
|---|---|---:|
| Start | Workbook's `Robins` | 11 |
| `S` Rename Sheet2 to `Birds.xlsx` | Workbook's `Robins` | 11 |
| `L` Define `Robins` on that tab | Workbook's `Robins` | 11 |
| `F` Append `+0` to the displayed formula | Tab's `Robins` | **29** |

`E` changes A2 to 47. `P` saves and reopens. The model tries each command once in any order and starts A2 at 11 or 29. It models the choice of name, not editing or XML. With the invariant removed, every path finished in the 652-state search. Preserving the name in the model passed both checks in 652 states.

I replayed all 120 orders for each starting value and each of `Birds.xlsx`, `Birds 1.xlsx` and `Robin's birds.xlsx` through the workbook service. I undid and redid each edit, calculated in full and reopened again. All 11,520 observations agreed with the model. **240 of 720 histories finished at 47 instead of 11.** In 30 of those, the two counts were equal on Enter. Only the later edit exposed the mistake. I checked 6,480 definitions, 8,640 inputs and 12,960 formulas and results in 4,320 saved files.

## Run the case

From the repository root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/bar-name.sh target/bar-name-review
```

The [native Classic case](cases/bar-name.sh) passed on `994d53f857e8f04a95ef4fd18670c99a67e3dc9f`. It failed only its last comparison on clean isolated `468eeaaf3d6a228e609e60fd42408d49418fc0f4` and `90d6aacda52bc88fe7310778f35fcbe53fb767bf` with the same libraries. The longer replay used the former. These are Linux runs without physical keys, a browser or live Excel.

With TLC 2.19 the first run should report `Invariant StillEleven is violated`. The next checks completion and the last also checks the value when the reference stays with the workbook.

```sh
mkdir -p target/bar-name-model
cp docs/reviews/codex/cases/BarName.{cfg,tla} target/bar-name-model/
cd target/bar-name-model
tlc -workers 1 BarName
sed '/^INVARIANT/d' BarName.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths BarName
sed 's/Preserve = FALSE/Preserve = TRUE/' BarName.cfg > Keep.cfg
tlc -workers 1 -config Keep.cfg BarName
```
