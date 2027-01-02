# Add one for 007 gives the visit to 7

**The button names the right card, but the worksheet stores the wrong identifier.** Add a visit for the text `007` returned by a formula. DNA Calc enters the number `7`. If that card exists, it gets the new visit. If it doesn't, the visit belongs to no card. Reopening and calculating fully leave the mistake in place.

## One press writes the wrong cell value

Create two tables on one worksheet. Name A1:B4 `Tags` and A7:B9 `Visits`. Type the formula in A2 and an ordinary number in A3.

| Row | A | B |
|---:|---|---|
| 1 | Tag | Stage |
| 2 | `="007"` | Seen |
| 3 | 7 | New |
| 4 | Owl | New |
| 7 | Tag | Birds |
| 8 | Owl | 3 |
| 9 | Owl | 5 |

1. Open the Board on `Tags`. Double-click the `007` card. In the Row panel, under `Visits`, press **Add one for 007**. A10 immediately contains **7**. The active cell is B10.
2. Enter **11** in B10. Undo that count, redo it, save as XLSX, reopen and calculate fully. `007` has no visits. The `7` card lists row 10. Owl still has rows 8 and 9.
3. Check the worksheet without using a Board figure. Put `=SUM(IF(Visits[Tag]=A2,Visits[Birds],0))` in D2 and fill through D4. The results are **0, 11, 8** instead of **11, 0, 8**. The total of 19 looks right.

`=TEXT(7,"000")` also fails. With the same visible label entered as `'007`, A10 contains text and the correct card gets the visit. The formula `="A07"` also works. If the identifier is already wrong, correct the **new row** to the intended text. Recalculating the source formula cannot change a stored number in another row.

## Adding two visits can hide the list from other cards

Replace A3 with `="008"` before starting. Repeat the first addition. The worksheet keeps all 19 birds, but the three cards account for only 8. Now press **Add one for 008** on the second card. Even **Owl** loses the Visits section. Undo the second addition and Owl's two visits return. Redo hides them again. Using `'007` and `'008` as the original tags leaves Owl's list intact.

The [link check](../../../apps/dna-view-board/src/links.rs#L70-L102) counts distinct, nonempty identifiers. With a matching header at least half must name cards. Both original Owl visits count as one distinct identifier. After the first addition, one of two matches. After the second, only one of three does. This hides the whole section without deleting the old records.

I used [Lean](cases/AddVisit.lean) to check the threshold before trying two different missing identifiers. With \(k\) distinct matching identifiers and \(m\) missing ones, an existing link survives another \(k-m\) distinct missing identifiers and disappears on the next. Correctly attributed additions alone cannot make it disappear. This proves the counting rule, assuming distinct cards and matching headers. The native replay checked which identifiers the Board actually wrote.

## What suggested the test

The [Board guide](../../user/board.md#L132-L134) says the new row belongs to the chosen card. Reading the [Row panel](../../../apps/dna-view-board/src/links.rs#L223-L252) suggested trying text that looks numeric. For a formula the panel takes the **display text** and sends it back through ordinary cell entry. For a typed value it keeps the original input, including the apostrophe. The [panel's lookup](../../../apps/dna-view-board/src/links.rs#L179-L187) compares actual values. Text `007` and numeric `7` do not match. The saved A10 is numeric, not a text identifier with a different display format.

The [TLA+ model](cases/AddVisit.tla) explicitly assumes this conversion. Before the native test, TLC found both a missing card after one addition and two visits assigned to the wrong card after reopening. Preserving the typed value in the model passed all three checks and completion in 1,248 states. These are predictions about a small model, not a search through the Rust program.

I replayed all 104 histories on clean Linux master `92c2d5a0f`. The replay varied which cards existed, which identifiers came from formulas and the two chosen cards. It entered 11 each time, undid and redid each count, reopened after each visit, then changed the second count to 47. All 1,248 states matched the predictions, including 1,768 new-row checks and 7,968 calculated readings. Of 208 added rows, **32** had the wrong key. In **20 histories** a wrong visit went to another card and in **six** it went to none. An independent XLSX reader checked 520 new-row keys, 1,680 per-card results and 312 totals in 312 files.

Pass the identifier's value and type to the new row, without copying the formula or reparsing the displayed label. Check both a reused empty row and an appended one. This is separate from [wildcard criteria](card-tags.md) and [filtering text digits](board-filter.md): it needs neither figures nor filters. This is a DNA Calc command, with no Excel counterpart to compare.

## Run the checks

The [native case](cases/card-visits.rs) uses the Board's actual link discovery and workbook service. The [driver](cases/board.sh) exposes the existing button and row readers in a build-directory copy of the view. It does not substitute its own entry code.

On clean Linux builds of `d5dac0a8f` and `d7d1814c2` all three controls passed. The three cases using formulas that returned text digits failed the final comparison. After the list vanished, direct reads of the original worksheet rows still gave Owl, 3 and Owl, 5.

```sh
bash docs/reviews/codex/cases/board.sh visits target/card-visits
lean docs/reviews/codex/cases/AddVisit.lean
```

For [TLC 2.19](README.md#calculation-progress-and-parallel-results), set `TLA2TOOLS_JAR` to the absolute jar path. Run the invariants separately to see all three counterexamples. The last run checks preservation of the typed identifier in the model only.

```sh
mkdir -p target/visit-trace
cp docs/reviews/codex/cases/AddVisit.{tla,cfg} target/visit-trace/
cd target/visit-trace
for check in Belongs Listed RightCard; do
    sed "s/^INVARIANTS .*/INVARIANT $check/" AddVisit.cfg > "$check.cfg"
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config "$check.cfg" AddVisit.tla
done
sed 's/ParseDisplay = TRUE/ParseDisplay = FALSE/' AddVisit.cfg > Keep.cfg
java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config Keep.cfg AddVisit.tla
```
