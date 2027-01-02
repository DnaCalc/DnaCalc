# Copying A and C can bring B's result

**Repaired.** [Excel set 35](../codex-answers.md#copied-tables-filters-headings-and-save-as-answered-on-2-january-2027-sets-34-and-35) established that an ordinary paste across a gap brings values. Use **Paste Formulas** to keep the formulas. DNA Calc now does both, and the copied formulas carry their own results. The example below describes the original failure. The [runnable case](cases/pending-copy.sh) now requests formulas explicitly.

On the affected build, a formula copied from C1 showed 29 from B1 even though the formula was `=47` and the clipboard said 47. In Manual, F9 corrected the formula. Using Paste Values first made 29 a number that survived F9 and reopening. With iterative calculation enabled, even Automatic could keep the wrong answer after a full calculation.

## Changing only the skipped cell changes the copy

1. In a new sheet in Automatic, enter `=11`, `=29` and `=47` in A1:C1. Hide column B. Switch to Manual. Leave all three formulas untouched.
2. Select A1:C1 and press Alt+; (Visible Cells Only). Copy. The selection contains A1 and C1 and the clipboard text contains 11 and 47. Paste into E4:F4.
3. F4 contains `=47` but shows **29**, marked stale. Copy E4:F4, use Paste Values in E8, press F9, save and reopen. F4 now shows 47. **F8 is a literal 29.**

On a fresh sheet, change just B1 before the copy. For the last row select E4:H4 to repeat the pair, then copy all four cells as values.

| Skipped B1 | Row 4 before F9 | Row 4 after F9 | Row 8 after reopening |
|---|---|---|---|
| `=29` | 11, **29** | 11, 47 | 11, **29** |
| `=53` | 11, **53** | 11, 47 | 11, **53** |
| `=47` | 11, 47 | 11, 47 | 11, 47 |
| `=47`, two pairs | 11, 47, **47, 11** | 11, 47, 11, 47 | 11, 47, **47, 11** |

No input changed after Copy, the formulas have no references and the destination was blank. Keeping the previous result of the **copied** formula would give 47. Recalculating it would also give 47. Neither policy explains a value that tracks B1.

Saves without the second paste distinguish the two effects. With the default calculation before saving, all 48 files held the correct second value, 47. With that option off, 18 of 48 files carried the skipped formula's result, including `#DIV/0!` for `=1/0`. The saved cell in one case read `<f ca="1">47</f><v>29</v>`. The file marked the result pending and reopened at 29 until F9. A literal 29 in B1 instead of `=29`, a blank B1 and Paste Values directly from the source all gave 47.

## Automatic can keep the wrong starting value

Enable iterative calculation in Automatic, with 100 iterations and maximum change 0.001. Replace the third source formula with `=IF(C1=0,47,C1)`. It starts at 47 and keeps its previous nonzero count. Repeat step 2 on a blank destination. F4 contains `=IF(F4=0,47,F4)`. Both a fresh start at zero and a start at C1's 47 lead to 47.

Instead F4 reports a **calculated** 29. With `=53` in B1 it reports 53. F9, full calculation, saving and reopening all preserve it. Copying C1 alone to F4 gives 47. The issue is the choice of starting cell: the formula can legitimately keep a nonzero count once given one.

In a second run, after pasting, I changed B1 to `=71` in both workbooks. After full calculation and saving, the only difference in the uncompressed XLSX parts was the copied formula's result, **29 versus 53**. This held for Paste, Paste Formulas, Transpose and the explicit two-cell selection. The C1-only and direct Paste Values controls produced identical files in each pair.

## What the model found

I started by checking whether Visible Cells Only and explicitly selecting the same records kept their order. I deliberately made the first model step into a hidden row or column. TLC detected both mistakes. All 3,150 ordinary Automatic worksheet trials passed, including Undo, Redo, reopening and an input edit. Reading the code for results carried along with formulas suggested checking Manual. The worksheet first showed `=47` displaying 29.

I then modeled formula placement and the carried result separately. Before I tried repeating the pair on a worksheet, [TLC](cases/PendingCopy.tla) found the last row of the table: select columns 1 and 3 of `11, 47, 47, 53` and paste once into a four-cell selection. The first pair and the total of 116 are correct, but the last two counts trade places. The fourth source column is unnecessary. The model also reproduced the earlier observation that copying values before F9 preserves the discrepancy. The Automatic iteration test came from reading the code, outside the model.

The model varies four sets of counts, all 15 nonempty column selections, one or two copies, and the order of F9 and Paste Values. Of the 240 histories, the model predicts 54 wrong displays and 27 wrong saved rows. Exactly one history saves the wrong order with the first pair still correct. Changing just the model to use each selected column's rank passes all three invariants and completion in 660 states.

On each of two builds I replayed each history six ways: Visible Cells Only or explicit selection, then Paste, Formulas or Transpose. The 1,440 trials included Undo and Redo before continuing. **324** showed incorrect pending values. Of 720 files with Paste Values first, **162** kept 330 incorrect numbers. Of 720 with F9 first, **none** did. The formula results after F9 were correct in all 4,608 positions.

An independent XML check found 12 affected files with the right total. In six of those, even the first pair was right. Every file matched its counterpart from the second build, part for part. These trials check DNA Calc against the prediction. The later Excel recording distinguishes Paste from Paste Formulas.

[Lean](cases/PendingCopy.lean) generalizes the exchange. Alternate 11 and 47 across the source, ending with 47 even when that requires two 47s together. Select only the endpoints. For an odd span of at least three columns, paste across one more cell than the span. Only the last pair reverses. For an even span the answers agree at every position. In 192 worksheet trials over spans 2 through 33, all 96 odd spans reversed just the final pair and all 96 even controls agreed. I checked the 3,648 saved numbers separately. The proof covers the model, not the Rust code.

## The formula and its result use different source columns

The [copy shape](../../../crates/calc-host/src/copy.rs#L432-L439) maps both axes to selected cells. [Formula placement](../../../crates/calc-host/src/copy.rs#L2225-L2239) uses that mapping. [Paste planning](../../../crates/calc-host/src/paste.rs#L947-L954) keeps only the selected row numbers for [carrying results](../../../crates/calc-host/src/paste.rs#L1090-L1095). [Classic](../../../crates/calc-skin-host/src/batch.rs#L1714-L1720) passes that plan to [the session](../../../crates/calc-host/src/session.rs#L2840-L2847) for [Manual or iteration](../../../crates/calc-host/src/session.rs#L4952-L4965).

[Copied::shown](../../../crates/calc-host/src/copy.rs#L1743-L1783) counts every column from the first through the last, including skipped ones. For A and C it cycles through **A, B, C, A** while the formulas use **A, C, A, C**. An equivalent gap between rows worked. The repair should use the same source coordinates and repetition period for both, including Transpose. Check the columns in addition to the sum.

This differs from [calculating too early](manual-fill.md) and [sending hidden rows to another program](visible-total.md). The first clipboard text is correct and the wrong value comes from a different cell. The [recorded Manual copy](../../../crates/calc-host/tests/manual_range_ops.rs#L1-L2) and [counter copy](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L1663) cover contiguous sources. The [Windows Excel question](excel-questions/pending-copy.md) asks about these exact selections.

## Run the examples

```sh
bash docs/reviews/codex/cases/pending-copy.sh target/pending-copy
lean docs/reviews/codex/cases/PendingCopy.lean
```

The original [ordinary Paste case](https://github.com/DnaCalc/DnaCalc/blob/5a87b1bbac223eb25d29642476a765debca8f940/docs/reviews/codex/cases/pending-copy.sh) failed only at its final comparison on two builds of `c51fa6c64791690925efd2bece7a19ef970ef96b`, a fresh build of `910ca1aa6eeba08b69dc7382475dec5889722aa9` and again on clean isolated Linux master `a0fcdf7bf88fbda1474da325aee80142fef07561`. The last two revisions have identical application code. Three Manual and two iterative examples differed. Both equal-count single-pair controls passed. On [e69fefc87](https://github.com/DnaCalc/DnaCalc/commit/e69fefc87edb27c031d8df55d40c812105ff43ee) all seven [Paste Formulas cases](cases/pending-copy.sh) passed. [Classic's own test](../../../apps/dna-shell/tests/system_clipboard.rs#L1533-L1634) passed for both commands. No browser or live Excel.

Run these [TLC 2.19](README.md#calculation-progress-and-parallel-results) checks separately. The first three should fail on `Source`, `Repeat` and `Permanent` respectively. The last checks the comparison rule.

```sh
mkdir -p target/pending-trace
cp docs/reviews/codex/cases/PendingCopy.{tla,cfg} target/pending-trace/
cd target/pending-trace
sed 's/Source Repeat Permanent/Repeat/' PendingCopy.cfg >Repeat.cfg
sed 's/Source Repeat Permanent/Permanent/' PendingCopy.cfg >Permanent.cfg
sed 's/UseSelection = FALSE/UseSelection = TRUE/' PendingCopy.cfg >Good.cfg
tlc -workers 1 PendingCopy.tla
tlc -workers 1 -config Repeat.cfg PendingCopy.tla
tlc -workers 1 -config Permanent.cfg PendingCopy.tla
tlc -workers 1 -config Good.cfg PendingCopy.tla
```
