# Paste erases a note on a row the filter hid

**The count stays at 29, but the note explaining it disappears from the saved workbook.** The same paste can replace the row's validation, conditional formatting and link. A count of 47 that the sheet used to reject now goes through without a warning.

In the example below, paste into B3 and B5 separately to keep everything attached to B4. **Fill Down** from B2 also worked. If you need only the numbers, Paste Values preserved the note and link in these trials.

## One copy, two visible destinations

| Row | A | B |
|---:|---|---:|
| 1 | Site | Count |
| 2 | Lake | 11 |
| 3 | Lake | 13 |
| 4 | Grove | 29 |
| 5 | Lake | 17 |

1. Add the note `Grove count` to B4. Leave B2 plain. Filter A1:B5 to Lake.
2. Copy B2. Select B3 and press Shift+Down once. The selection runs to B5 because the filter hides row 4. Paste once.
3. Undo restores the note. Redo loses it again. Save as XLSX, reopen and clear the filter. B3:B5 read **11, 29, 11**. B4 has no note.

The note disappears at Paste, before Undo or saving. In the control workbooks the saved comments include `Grove count` at B4. With a note only at B4, the single paste leaves no comment there. When B2 also has a note, the 29 from Grove acquires the note `Lake count` instead. A link to D4 can likewise disappear or point to D2.

## The next entry exposes a change that looks harmless

Start again without notes. Give B3:B5 custom validation `=B3<=30` with a Stop alert. Use the same formula for a pink conditional fill. Give B2 both rules with `=B2<=50`. Repeat the paste, save, reopen, clear the filter and try typing 47 in B4.

| Action | Count in B4 | Highlight | Enter 47 |
|---|---:|---|---|
| Paste separately into B3 and B5 | 29 | Pink | Refused |
| Fill Down on B2:B5 | 29 | Pink | Refused |
| Paste once into B3:B5 | 29 | Pink | **Accepted** |
| Same paste, B2 limit 20 instead of 50 | 29 | **None** | Refused, and 29 already fails validation |

In the separate-paste file, B4 keeps `B4<=30` for both rules. In the single-paste file, the saved rule covers `B3:B5` with `B3<=50` relative to the first cell. **The number and highlight alone cannot tell you which rule survived.**

## What the models predicted

I first checked the **source**. In 630 Classic trials, copying Visible Cells Only and pasting the visible cells separately agreed across all 105 nonempty row and column selections from a four-by-three grid. I checked the relative rules again after changing a referenced threshold. That search found no fault.

Reading the code suggested checking the **destination**. I modeled what happens if Paste skips filtered rows for counts but applies the rules to the whole rectangle. Before I tried that paste in Classic, [TLC](cases/FilteredRules.tla) found a history in which every count, highlight and current validation check agrees with the control. After Undo, Redo, reopening and clearing the filter, the next entry of 47 succeeds where it should fail. TLC first kept only B3 visible in the destination. The same failure occurred with both endpoints visible, as above.

I replayed all 504 histories on each of two builds. The model varied which of three rows showed, the old and incoming limits including no rule, batch or separate paste, and the next entry. Every prediction agreed with Classic. Of 252 single pastes, **162 changed rules on skipped rows**. The next entry in B4 was accepted unexpectedly 12 times and refused unexpectedly 30 times. Six of those 42 changes were invisible even to the validation check and fill before typing. No separate paste changed a skipped row. With one selection for both counts and rules, the model passed all three checks and completion in 1,428 states.

I checked the notes and links separately, outside the model. In 96 trials with and without reopening before Paste, 18 of 24 single pastes changed B4. Six had nothing to lose or copy. All 72 separate-paste, Fill Down and Paste Values controls left B4 alone. The saved XML matched the worksheet in all 96 files.

## The last paste sets both groups' limits

[Lean](cases/FilteredRules.lean) checked a further prediction before the worksheet runs. Paste into one group, reverse the filter and paste into the remaining rows. When both parts of a record use the visible rows, the order cannot matter. If only the count respects the filter, the last limit wins everywhere. Any entry strictly above the smaller limit and at most the larger one distinguishes the two orders.

For example, give two Lake rows 11 with a limit of 30, and two Grove rows 29 with a limit of 50. Clear the filter. Both orders give the same four counts and **a total of 80**. After reopening, try entering 47 in each row. With Grove pasted last the total reaches 188. With Lake last it stays at 80. Separate pastes allow just the two Grove entries and give 116 in either order.

I tried all 14 ways of splitting four rows into two nonempty named groups, both orders, with and without reopening between groups. All 28 pairs of batch pastes changed the decision on every row. All 28 separate-paste pairs agreed. The 112 workbooks held the predicted counts, totals and rules. This is a proof about the model and a bounded test of the application.

## Paste skips cell edits but still applies other changes

Classic [prepares the transfer](../../../crates/calc-skin-host/src/batch.rs#L1689-L1718) through [the host](../../../crates/calc-host/src/merge.rs#L196-L205). [Copy](../../../crates/calc-host/src/copy.rs#L2690-L2704) prepares [conditional rules and validation](../../../crates/calc-host/src/copy_metadata.rs#L736-L836), [links](../../../crates/calc-host/src/copy_metadata.rs#L942-L964) and [notes](../../../crates/calc-host/src/copy_metadata.rs#L985-L1007) for the destination rectangle. For [one copied row](../../../crates/calc-host/src/paste.rs#L956-L962), [Paste](../../../crates/calc-host/src/paste.rs#L1074-L1076) then [excludes hidden rows](../../../crates/calc-host/src/paste.rs#L819-L837) from cell writes, clears and direct formats. The other changes survive.

[Fill Down](../../../crates/calc-host/src/paste.rs#L787-L798) also [keeps the attachments](../../../crates/calc-host/src/copy_metadata.rs#L352-L460) of the skipped cells. Apply that same exclusion when a one-row paste skips destinations. Preserve the existing distinctions for multiple source rows, manually hidden rows and entirely hidden destinations. The earlier repairs cover [Fill Down](../findings.tsv#L303) and [Skip Blanks](../findings.tsv#L265), neither of which the failing paste uses.

[Windows Excel sets 35 and 36](../codex-answers.md#L134-L138) confirm the repair for [ordinary Paste](excel-questions/filtered-rules.md). Paste Special writes the filtered rows, including Paste Values from the ribbon. In Classic, [All using source theme](theme-rows.md) can still skip a formula on one of those rows.

## Run the checks

```sh
bash docs/reviews/codex/cases/filtered-rules.sh target/filtered-rules
lean docs/reviews/codex/cases/FilteredRules.lean
```

The [native case](cases/filtered-rules.sh) failed only at the last comparison on clean isolated Linux master `87724903319e3543d62f624e1a1cd6c740775468` and with the earlier `910ca1aa6` build. The fresh build started on `a0fcdf7bf`. Only the benchmark tools and tracker changed across these revisions. All three single pastes differed and all six controls passed. Classic's native page and workbook service handled the key and clipboard events. No browser or live Excel.

For [TLC 2.19](README.md#calculation-progress-and-parallel-results), set `TLA2TOOLS_JAR` to the absolute jar path. Run the following from the repository root. Each single-invariant check should fail. The final run checks the proposed selection rule in the model only.

```sh
mkdir -p target/filtered-trace
cp docs/reviews/codex/cases/FilteredRules.tla docs/reviews/codex/cases/FilteredRules.cfg target/filtered-trace/
cd target/filtered-trace
for check in Preserved NoSurprise NoLoss; do
    sed "s/^INVARIANTS .*/INVARIANT $check/" FilteredRules.cfg > "$check.cfg"
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config "$check.cfg" FilteredRules.tla
done
sed 's/KeepRules = FALSE/KeepRules = TRUE/' FilteredRules.cfg > Keep.cfg
java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -config Keep.cfg FilteredRules.tla
```
