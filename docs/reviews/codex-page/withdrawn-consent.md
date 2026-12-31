# The first pupil on a new register keeps a trip place after consent is withdrawn

**High · wrong saved booking and charge.** After the last pupil is deleted, the App asks for a value in a calculated column. Filling it with the correct number for today can leave the school counting a pupil without consent tomorrow. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [remain20.xlsx](cases/remain20.xlsx). Select E2. [Trip is calculated](cases/classin20b.png) as `=IF(AND(C2,D2="Yes"),1,0)`. The register has one pupil. H1 counts places and K1 charges 45 per place.
2. Right-click row number 2 and choose **Delete** to empty the register. Switch to App.
3. Enter ID `S21`, select Class **A**, tick Present and choose **Yes** for Consent. Enter `1` in [the Trip field](cases/classfill20a.png) and click Submit. Check that S21 has one place.
4. In Grid change D2 to `No` and press Enter. Select E2. Use File → Save As and open [the download](cases/reserve20b.xlsx) in a fresh session. Compare E2, H1 and K1 with the App.

**Observed.** [Grid shows No, one place and 45 due](cases/reclass20b.png). E2 contains the constant 1. [The App still lists S21 with Trip 1](cases/newroll20b.png). The table definition retains the Trip formula throughout, including in the empty register. The App gave no indication that typing 1 would override the calculation.

**Expected.** A pupil without consent counts for zero places and zero charge. The entry form section of `docs/design/front-end/MINI_APPS.md` says “A column with a formula has no field: the new row calculates it.” Leaving Trip blank in step 3 gave the same initial place. After the withdrawal [E2 still contained the formula and all three numbers were zero](cases/reclass20c.png), including after reopening [the control file](cases/reserve20c.xlsx).

**Frequency.** 2/2 fresh opens through saving, reopening and saving again. In the first run Undo and Redo switched Consent back to Yes and then No. Both kept the fixed place.

**Next pupil.** In fresh opens of both affected downloads I tried S22 with the same Class, Present, Consent Yes and Trip 1. The App [refused to override the calculated column](cases/deny20.png) both times. Clearing just Trip and resubmitting [gave S22 a working formula](cases/twochildren20.png) and left S21 with the fixed 1. The register then billed 90 for one eligible pupil.
