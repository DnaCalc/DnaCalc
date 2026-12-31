# Closing the App loses both winter fee changes after Tab and Save As

**Medium · lost work.** The school can send out last term’s draft prices after revising both amounts on screen. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh session open [rates40.xlsx](cases/rates40.xlsx). Switch from Grid to App and choose **Winter rates**. These are ordinary inputs. There is no Apply button on this page.
2. Click Standard, press Ctrl+A, type `7200.75` and press Tab. In Provisional press Ctrl+A, type `6950.75` and press Tab. Check [both changes with the focus in Bus](cases/ratefees40a.png).
3. Choose **Print summary…**, check the two prices and close the preview. Choose **File → Save As**. Wait for the download. Open **File** again and choose **Close**.
4. Open [the downloaded copy](cases/fees40b.xlsx) in a fresh session. Check Intake N3 and N4 and return to Winter rates.

**Observed.** The App shows both new prices. The title says Unchanged and the foot of the page says “Previous valid inputs”. Neither field identifies an outstanding edit. [Print summary](cases/printfees40b.png) shows 7,150.25 and 6,800.50. [File says there are no changes](cases/filefees40a.png) and Close goes straight to [a blank workbook](cases/closefees40a.png). The two entries are gone. [The saved prices](cases/backfees40b.png) are still 7,150.25 and 6,800.50.

**Expected.** The user should have a chance to keep these edits before Close discards them. Even if Tab only moves focus, Save As should make clear which prices it leaves out. The “Working in it” section of `docs/design/front-end/MINI_APPS.md` describes filling in an App and saving the workbook to send back. [Pressing Enter in each field](cases/viewfees40c.png) before moving on lets the same two prices through and preserves them on reopening.

**Frequency.** 2/2 fresh opens through Close and a fresh reopen of each download. The Enter control worked on another fresh open. In one additional test with Tab after Standard and Enter after Provisional, the download contained the old Standard and new Provisional.
