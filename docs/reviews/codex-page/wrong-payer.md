# Moving the last held receipt back can credit another family with 375.50

**High · wrong payment saved.** A clerk moving a receipt between Held and Banked can change the account it belongs to. The same two arrow shortcuts work correctly if the clerk explicitly chooses the Status setting already shown. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [oneheld13.xlsx](cases/oneheld13.xlsx). On Cash select E7. R06 belongs to F01. Its 375.50 is the only amount still held.
2. Switch to Board. Check that Lanes shows Status. Leave that setting alone. Select [R06 under Held](cases/lane13x.png).
3. Press Ctrl+Left to bank it, then Ctrl+Right to move it back. Keep the same card selected and make no menu choices. Repeat more slowly to see what changes between the two keys.
4. In Grid check Cash B7, E7 and I1:I2. File → Save As. Open [the download](cases/paidto13b.xlsx) in a fresh session. Check Cash again, then choose Payments → Outstanding.
5. For comparison, open the original fresh and repeat, but before selecting R06 change Lanes to Account and back to Status.

**Observed.** The first move banks R06. As soon as Held empties, [Lanes switches itself to Account](cases/allbank13x.png). Focus stays on R06. The second move [puts R06 under F02](cases/back13x.png). There is no prompt. Undo once returns it to F01 but leaves it Banked. Redo puts it back on F02.

[After reopening](cases/payer13b.png), Cash shows 2,895.50 banked and zero held. [The App](cases/paywrong13a.png) credits F02 with 1,775.50 paid against 1,330 due. Its credit has risen from 70 to 445.50.

**Expected.** The Board should keep using Status while moving cards between those lanes. In the [explicit Status comparison](cases/ac13chosen.png), the same keys return R06 to Held with F01 unchanged, 2,520 banked and 375.50 held. The Board section of `docs/user/README.md` describes Ctrl with the left or right arrow as entering the new status in the row. The user made no choice to start editing accounts.

**Frequency.** 2/2 fresh opens through both shortcuts and fresh reopening of each download, one with Undo and Redo before saving. Also seen in a slower run with a pause between keys.

**One held key can do it too.** In two further fresh opens, first change Cash B7 to F03 in Grid. Select [R06 on the Status Board](cases/own13hold.png). Hold Ctrl+Left for one repeat. I sent Chrome one Left keydown with Ctrl, one auto-repeat 560 ms later and keyup. Both runs banked R06 and reassigned it to F02. [F03 still owes 350](cases/feeleft13hold2.png) instead of having 25.50 credit.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh opens, Ctrl+Left followed by Ctrl+Right again [saved R06 as Banked under F02](cases/payer43b.png). After reopening, Outstanding gave F02 a credit of 445.50 both times. In one fresh control with Lanes set to Account and back to Status, [R06 stayed with F01 and returned to Held](cases/payer43c.png). F02 kept its 70 credit.
