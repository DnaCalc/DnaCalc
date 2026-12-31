# Deleting an empty Notebook erases a deposit moved to the final budget

**High · lost formula.** After a cut and paste between Notebooks, clearing out the empty draft removes a calculation from the final budget. The deletion prompt gives no warning about the other Notebook. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. From a blank workbook choose Notebook. Enter `Deposit = 12 * 345` and press Ctrl+Enter. Use the name menu at top left to name this Notebook `Draft`.
2. From that menu choose **New Notebook**. Enter `Rent = 3850`, press Ctrl+Enter and name it `Final`.
3. In Draft select the Deposit entry and press **X** in command mode. Switch to Final, select Rent and press **V**. Check that [Final now has both entries](cases/depositb.png), including Deposit at 4,140, and [Draft is empty](cases/draftempty.png). To start here, open [moved8.xlsx](cases/moved8.xlsx) in a fresh session and choose Notebook.
4. In Draft open the name menu and choose **Delete**. Read [the prompt](cases/depositwarna.png) and select **Delete worksheet**.
5. Inspect Final. Undo, revisit Final and Redo. Save As. Open the download in a fresh session and return to Notebook.

**Observed.** The prompt refers only to Draft and its hidden worksheet. Final now has Rent and a `#REF!` entry telling the reader to type Deposit again. Undo restores the formula. Redo loses it. [The download](cases/depositb.xlsx) [reopens with the loss](cases/afterdelb.png).

**Expected.** A person should be able to move a calculation out of a draft and safely retire the draft. The user guide in `docs/user/README.md`, “Several of one kind”, says each Notebook keeps its formulas on a worksheet of its own and describes warnings when deleting one affects other work. This formula is just multiplication, with no references to Draft. If it still belongs to Draft’s worksheet after the move, the prompt should at least warn that Final will lose Deposit.

**Frequency.** 2/2 fresh books through deletion, saving and reopening, one with Undo and Redo. Also reproduced starting at step 4 with the attached file. In that file [Final’s side panel](cases/kept8.png) places Deposit on Notebook!B2, even though Final’s own worksheet is Notebook (2). Choosing **Leave hidden** in a separate fresh open preserved 4,140 through saving and reopening. In a different budget an ordinary formula referring to a name in Draft did trigger a warning.
