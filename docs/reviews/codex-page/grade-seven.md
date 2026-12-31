# Multi-Select cannot take Grade 7 out of a grant list

**Medium · blocked filter change.** A clerk who adds Grade 7 to check a second batch cannot remove it again with the same buttons. Five claims for 2,860 stay selected instead of two for 530. Both 7 buttons remain visibly selected. The grant entries are intact. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh session open [claims42.xlsx](cases/claims42.xlsx). On Claims the Grade slicer shows 7 twice. B2 and B7 are numeric 7. B4 is text, entered as `'7`. J1 adds the visible grants and L1 counts the visible claims.
2. Click **8**. Check [two claims for 530](cases/eightskip42a.png). Turn on **Multi-Select** with the checklist button above the grades.
3. Click the upper **7** once. [Both 7 buttons turn blue](cases/change0skip42a.png). Click the same **7** again to remove it. When it stays blue, click the lower **7** too.
4. Choose File → Save As. Open [the download](cases/skip42b.xlsx) in another fresh session and check the selection and J1.

**Observed.** Neither button takes any of the Grade 7 claims out. V01, V03 and V06 [stay with the two Grade 8 claims](cases/change2skip42b.png). The file retains filters for 7 and 8, and [reopens at 2,860](cases/again42b.png).

**Expected.** A second click in Multi-Select should undo the first selection. Even if the two kinds of 7 are treated as separate grades, switching both off should be possible. Removing 1,800, 240 and 290 leaves 420 + 110 = 530. The subtotal itself agrees with the rows shown.

**Frequency.** 2/2 fresh opens through saving and fresh reopening. In a [control with numeric 7 in B4](cases/plain42.xlsx), there was one 7 button. Clicking it twice in Multi-Select [returned to 530](cases/lessplain42.png).

**Keyboard modifier and recovery.** In two more fresh opens, leave Multi-Select off and hold Ctrl for all three clicks on the two 7 buttons. Both runs still saved 2,860. Release Ctrl and click 8 alone to [recover the two claims for 530](cases/recover7b42.png).
