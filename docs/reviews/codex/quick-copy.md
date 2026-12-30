# A quick Paste takes prices from the window opened last

**Open · 2026-12-30 · DNA Calc Classic**

Copy two prices in one workbook. In another, copy just 7 and immediately paste it. If the clipboard still returns the previous table, **Classic can put 17 and 29 in the sheet, erase a formula and save 46 instead of 47**. Reversing which window opened first avoids the loss.

## Two copies, one Paste

1. Open two blank workbooks in separate windows of one application. In both put 17 and 29 in A1:A2, `=8*5` in B2 and `=SUM(B1:B3)` in B4. Put 7 in D1 of the older window.
2. In the newer window copy A1:A2. In the older window copy D1. Press Ctrl+V at B1 before the clipboard confirms the second write. Let it return the first table with its original copy number.
3. Save both as XLSX and reopen. Compare with receiving the first copy as plain text, or doing the same steps with the windows' roles reversed.

| Window receiving Paste | Previous clipboard data | B1 | B2 after reopening | B4 |
|---|---|---:|---|---:|
| Newer | Table | 7 | `=8*5` | 47 |
| Older | Text | 7 | `=8*5` | 47 |
| Older | Table | 17 | 29, formula gone | **46** |

The [existing quick Paste test](../../../apps/dna-shell/tests/system_clipboard.rs#L554-L583) requires the latest Copy while the browser still reports the previous table. The [change that introduced the test](https://github.com/DnaCalc/DnaCalc/commit/c4a70a685b12e29c9bcea3c6d81f2e6251a1126d) describes that case. Here both copies come from Classic. There is no Cut and no external edit, unlike [pasting new text after Cut](old-cut.md). Undo restored the formula and 40. Redo saved 46 again.

## Reproduce

```sh
CASE=quick_copy CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3 bash docs/reviews/codex/cases/old-cut.sh
```

The [case](cases/old-cut.sh#L191-L235) uses the native Classic pages and workbook service. It holds the second clipboard reply until after Paste and returns the first page's own output. It tests the clipboard bridge, not how often a browser or OS delivers this sequence. No Excel involved.

On a fresh build of isolated master `df26904663ca356d8e2217c9f84227b7cc408e0c`, Linux x86-64, Rust 1.94.1, default workbook settings, no random inputs, all 23 existing clipboard tests passed. The case above failed only on its last comparison. The first Copy was numbered 203 and the second 103. When they were numbered 102 and 204, the table worked.

## The earlier Copy can have the higher number

In 96 further trials, eight pastes used the old prices. All eight received the previous table in the older window while the second write was pending. Four two-row copies overwrote B2. Four one-row copies left B2 alone but put 17 in B1. The other 88 agreed with the completed copy or move. Checked one and two windows, Copy and Cut, a number and a formula, text and tables, Undo, Redo and reopening. These trials used the unchanged page and workbook code built at `879c2d2fa`.

In 12 more pairs I held the two workbooks fixed and swapped only the starting copy numbers. All six table pairs changed result. All six text pairs kept the latest copy. Even when **both copies showed 7**, copying `=D3+2` from E3 to B1 should give `=A1+2`. With A1 at 11 and then 21 the working copy gave 13 and 23. The other gave a fixed 7 both times, including after reopening.

**Hypothesis:** [each window starts numbering when it opens](../../../apps/dna-calc-preview/src/system_clipboard.rs#L11-L14) and [increments its own counter](../../../apps/dna-kit/src/paste_special.rs#L146-L154). [Quick Paste compares these numbers](../../../apps/dna-kit/src/paste_special.rs#L516-L539) as if they ordered copies across windows. The [text path](../../../apps/dna-kit/src/paste_special.rs#L541-L556) skips that comparison. Check a second window reopened after a session restore too. I found no prior report of this ordering problem in either tracker or review index (related: dc-971p.74 and dc-mlgfi).
