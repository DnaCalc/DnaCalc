# Does repeating a paste in B1 remove B2's link?

**Yes, if they share one link.** [Windows set 37](../../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37) confirms the entire range loses its link when partly overwritten. Filling C1 from B1 when both share a link leaves neither linked.

Use Excel for Windows. Record the build, region, prompts, displayed counts and the cells from which the link opens. Save each stage to a separate XLSX. In the worksheet XML record each hyperlink's `ref` and `location`.

1. Put 11 in A1 and `Lake notes` in D1. Give A1 a link to D1 on this sheet, keeping the number. Enter `=SUM(B1:B2)` in C1. Copy A1, select B1:B2 and paste once. Do both links work? Is there one link over the range or one per cell?
2. Copy A1 again, select only B1 and paste. Which cells still link to D1? Check after Undo, Redo and reopening. Repeat on a fresh sheet with a save and reopen between the pastes.
3. Compare with making the first two copies separately, first B1 then B2. Also try an unlinked number for the second paste. If possible, compare with a single hyperlink originally assigned to the whole range B1:B2.
4. On two blank destination columns copy A1 to each adjacent pair once. In the first column use B1:B2, B2:B3, B3:B4. In the second use E2:E3, E1:E2, E3:E4. Do the two columns have the same four links?
5. On a fresh sheet with only the linked A1 and its target in D1, press Ctrl+R on A1:C1 and then B1:C1. Does B1 keep the link it supplied to C1? Compare with Ctrl+R on A1:B1, then twice on B1:C1. Check all three links after reopening.

[DNA Calc results](../link-copies.md)
