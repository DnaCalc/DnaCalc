# Opening the evening register silently closes the matinee and loses an unsubmitted sale

**Medium · lost work.** The clerk opens another file to check a ticket. If both files are called Gate.xlsx, all six entries for a 1,500 sale disappear. No submitted sale is lost. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Keep [the matinee register](cases/matinee31/Gate.xlsx) and [the evening register](cases/evening31/Gate.xlsx) in separate folders with the same filename, `Gate.xlsx`. Open the matinee file in a fresh session. It has four tickets and cash of 985.
2. Choose App → Sale. Enter ticket `505`, Stage **Ready**, Pass **Patron**, Seats `2`, Discount `50` and Paid `1500`. Press Tab out of Paid. [Leave this sale pending](cases/gatefirst31a.png).
3. From the App choose **File → Open** and open the evening Gate.xlsx. In Grid use **View → Switch Windows** to return to the matinee.
4. Check App → Sale and Totals. The evening register has six tickets and cash of 1,542.

**Observed.** There is no prompt to close the first file. [Switch Windows offers only one workbook](cases/filenames31a.png), the evening register. [Its form is empty](cases/lateronly31a.png). The matinee is no longer open. The clerk cannot return to the draft.

**Expected.** Warn before closing a workbook with a filled form, or keep both workbooks available. The entry form section of `docs/design/front-end/MINI_APPS.md` says an unsubmitted row stays out of the file. The problem is losing the only copy of the entry when the clerk asked to open another file and never chose Close.

**Frequency and controls.** 2/2 fresh starts. In a third fresh session I changed only the second filename to `Late.xlsx`. [Switch Windows offered both](cases/filenames31c.png). Returning to 1 Gate.xlsx → App → Sale showed all six fields intact. Submit charged 2 × 775 − 50 = 1,500, and [cash rose to 2,485](cases/totalsonly31c.png). The sale and zero balance on ticket 505 survived saving and reopening.

In a further fresh session with both files named Gate.xlsx, I clicked Submit before step 3. This time DNA Calc [asked whether to close Gate.xlsx](cases/keepearly31d.png). Keep open preserved the matinee. The loss above needs no edit in the other file, unlike [the two open budgets](second-budget.md).
