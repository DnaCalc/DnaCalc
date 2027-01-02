# Independent DNA Calc findings

**For current repair status see [master's register](../findings.tsv), source `reviewer`.** This index records what the independent review reproduced at the revision shown. An old Open label means the reviewer had not retested a repair then. It does not override the register. See [the latest checks](STATE.md#resume-here) for what ran again and any new cases beside a repair.

The [calculation checks](#calculation-progress-and-parallel-results) compare TLA+ and Lean predictions with native worksheet runs. They count work as well as checking answers.

Ordered by impact. CalcForms findings live here. The [CalcVBA index](https://github.com/DnaCalc/CalcVBA/blob/codex/findings/docs/reviews/codex/README.md) covers the VBA engines. See [status](STATUS.md) and the [combined checkpoint](STATE.md).

| State | What goes wrong | Reproduced on |
|---|---|---|
| Open follow-up | [Saving after typing into a spill loses the entry or prevents reopening](blocked-save.md). Save while calculation is pending or after cancelling it. Reopening restores 13 in place of 97. With `=97` the file will not open | DNA Calc a9eceaee9, 294383206, fbb38d980, cf102e720 |
| Open | [Paste and Fill Down overwrite hidden counts from a fixed array](fixed-rows.md). One paste changes only half a filtered row. Reversing two pastes gives 704 or 3,008 instead of 1,856 | DNA Calc 31541a0e6, a9eceaee9 |
| Open | [Enter on an unchanged formula switches table columns](shown-field.md) when the headings differ by a nonbreaking space. The first row can look right while 32 added rows give a total of 726 instead of 1,878 | DNA Calc 0ed078a29, b66f46f90, 3c1c35be0, 9b7abea52, 10abf90b0 |
| Open | [INDIRECT reads one site's count four times](relative-band.md) when a name refers to a relative whole row or column. Both totals can show 116. After one edit the total reopens at 164 instead of 128 | DNA Calc 8b96da2b2, e89f91945, 2ed9a60e5, b66f46f90, 9b7abea52, 10abf90b0 |
| Open | [All using source theme skips a formula on a filtered row](theme-rows.md). After one edit the total is 105 instead of 141. Transposing the same single cell puts the formula in every row | DNA Calc 10abf90b0, 31541a0e6 |
| Open | [Cut leaves a sparkline reading the old cells](cut-readings.md). Reusing them reverses a rising trend while the total stays 87. Moving only dates can shift the peak in the grid and Print Preview | DNA Calc cf102e720 |
| Open | [Cut moves a formula but leaves its sparkline behind](cut-line.md). A cell reports a rise of 18 over a line that falls by 18. All 128 lines can show the opposite change even when every last point and sum agrees | DNA Calc fbb38d980, cf102e720 |
| Open | [Delete moves a formula but leaves its sparkline behind](shift-line.md). After one edit the cell shows 11 beside a rise to 47. All 64 lines can show the wrong trend while both totals agree | DNA Calc 9b7abea52, b8d9089ae, 10abf90b0 |
| Repaired [996e26f6a][ten] | [A second Save loses a number or makes the workbook unreadable](released-rows.md). Enter 97 below a shortened spill, save, change another cell and save during calculation. Reopening gives 44 instead of 141. With `=97` the workbook will not open | DNA Calc 0ed078a29, 8b96da2b2 |
| Repaired [996e26f6a][ten] | [Text to Columns overwrites a spill with Replace off](split-guard.md). Writing 29 over a displayed 29 removes 47 from the next row. Writing 76 keeps the sum but drops the count from two to one | DNA Calc 0ed078a29, 27f4a7b22, 8b96da2b2 |
| Repaired [996e26f6a][ten] | [Fill Right changes a sparkline on a filtered-out row](filter-line.md). One Ctrl+R erased 32 charts without changing any numbers. A hidden chart can also switch inputs and show a rise to 47 instead of a fall to 11 | DNA Calc e69fefc87, 0ed078a29 |
| Repaired [996e26f6a][ten] | [Pointing at B2 makes a formula read A2](point-column.md) when the headings differ by a space. Both rows can be wrong while their sum stays 40. Changing only A2 makes the sum 58 after reopening | DNA Calc 14a46e444, e69fefc87 |
| Repaired [996e26f6a][ten] | [Add one for 007 gives the visit to 7](card-visits.md). A formula supplies the text but the Board stores a number. Adding two visits this way can hide the list from other cards | DNA Calc d7d1814c2 |
| Repaired [996e26f6a][ten] | [To table changes which cells a card reads](card-column.md). Every card uses `$F$1`, but the second worksheet row reads F2. Changing F1 leaves 32 instead of 36 after reopening | DNA Calc d7d1814c2 |
| Repaired [996e26f6a][ten] | [Ctrl+Enter can leave a row reading the previous count](enter-rows.md). An existing formula makes a fill total 32 instead of 50. Changing the second count leaves 32 instead of 68 after reopening | DNA Calc 92c2d5a0f |
| Repaired [996e26f6a][ten] | [The Board counts one visit for two cards](card-tags.md). The offered sum for `Finch?` includes `FinchA` and shows 40 instead of 11. To table saves the same error | DNA Calc 92c2d5a0f |
| Repaired [996e26f6a][ten] | [Skip blanks can leave a sparkline reading another row](skip-line.md). Include a blank beside a number and the chart can show a rise to 47 where the count fell to 11. The total stays right | DNA Calc 2784ea83e |
| No fault: [Excel does the same](../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37) | [Pasting into B1 again removes B2's hyperlink](link-copies.md) after one paste into B1:B2. Both cells share a link. [Fill Right can remove the source link](link-copies.md#fill-right-can-remove-the-source-link) | DNA Calc 2784ea83e, 14a46e444, 0ed078a29, 10abf90b0 |
| Repaired [2296bc9f3][tables] | [Paste erases a note from a filtered-out row](filtered-rules.md). The count stays at 29, but its link, highlight and validation can change. A limit of 30 now lets 47 through after reopening | DNA Calc 877249033 |
| Repaired [2296bc9f3][tables] | [Copying A and C can bring B's result](pending-copy.md). In Manual, `=47` shows 29 and Paste Values makes it permanent. With iteration on, even a full calculation can keep 29 | DNA Calc a0fcdf7bf |
| Repaired [2296bc9f3][tables] | [Sort A to Z moves a sighting into the filter heading](filter-heading.md) when the whole list is selected. A total falls from 40 to 29. Even when the heading stays first, Reapply can reverse the sort after reopening | DNA Calc c51fa6c64 |
| Repaired [2296bc9f3][tables] | [One paste across two tables changes 40 to 58](paired-headings.md) in a defined name, a spill and a fixed array. After an edit they reopen at 58 instead of 84. Pasting one table at a time keeps both references | DNA Calc 1036da549 |
| Repaired [2296bc9f3][tables] | [Renaming a heading and typing the old name back changes a total from 29 to 11](total-heading.md). A trailing space in the other heading makes all eight Total Row functions switch columns. Undo restores the reference | DNA Calc bb1909ac9 |
| Repaired [2296bc9f3][tables] | [Widening a table and shrinking it back changes a total from 11 to 29 to zero](resized-count.md). A space in `[Count ]` redirects the formula. [New rows inherit the broken reference](resized-count.md#new-rows-inherit-the-error) and give 0 instead of 94 after reopening | DNA Calc bb1909ac9 |
| Repaired [2296bc9f3][tables] | [Save As writes a zero where the renamed workbook shows 11](saved-file-name.md). A reader of saved results gets the old file name and a zero. Saving again corrects both | DNA Calc bb1909ac9 |
| Repaired [0571b7d38][jan2] | [Deleting a sheet copy changes 47 to zero on the original](copied-table-address.md). DNA Calc names the copied table `K3`, then rewrites a reference to cell K3. Renaming the copy can redirect the formula to 29 instead of 53 | DNA Calc a419f79f4 |
| Repaired [0571b7d38][jan2] | [Renaming a table changes a total from 40 to 22](table-scope.md) without editing the formula. [Copy Sheet can choose the conflicting name itself](table-scope.md#copy-sheet-chooses-the-conflicting-name-itself). After a count changes, the file keeps 22 instead of 48 | DNA Calc 36a1c43a8 |
| Repaired [0571b7d38][jan2] | [Enter on an unchanged formula changes 11 to 29](bar-name.md) when a tab shares the file name. After editing the local count, two identical displayed formulas reopen at 47 and 11 | DNA Calc 468eeaaf3 |
| Repaired [0571b7d38][jan2] | [A local `Größe` breaks a reference to the workbook's `GRÖSSE`](let-workbook-name.md). Entry gives `#NAME?` instead of Excel's 198. Apply Names or a rename can turn a working 198 into 0 under IFERROR. It reopens as 0 instead of 94 after an edit | DNA Calc 8af206287 |
| Repaired [0571b7d38][jan2] | [Save during calculation keeps 65 old counts after a name edit](saving-birds.md). [Filter or Hide Rows can do the same](saving-birds.md#a-filter-saves-40-for-the-visible-29). The file stores 11 or 40 while the sheet finishes at 29 and reports no unsaved changes. Saving again then writes 29 | DNA Calc 4c5e411b3, 6bdd55688 |
| Repaired [0571b7d38][jan2] | [FORMULATEXT gives `[0]` where the Formula Bar shows `Birds.xlsx`](formula-bar-text.md). A check against the displayed formula returns 0 instead of 47, even with only one tab | DNA Calc 468eeaaf3 |
| Repaired [252a3e103][names] | [F3 lists `été` as A1 but inserts a name that reads A2](pasted-name.md). Paste List replaces a formula on the next row and a total reopens as 0 instead of 76 | DNA Calc fc47beb6d |
| Repaired [192a08957](https://github.com/DnaCalc/DnaCalc/commit/192a08957cbc3cdc72faffa3c57ba15bc7290b41) | [Changing `Robins` to `ROBINS` and back removes `Sheet1!` from a formula](name-qualifier.md). A name added on Sheet2 then makes it save 47 instead of 11 | DNA Calc 9d5166eb3 |
| Repaired [252a3e103][names] | [Typing `Aether` in the Name Box creates a workbook name](name-box.md) instead of going to the sheet's `Æther`. Another sheet changes from 0 to 11 without a cell edit | DNA Calc 39a2e473e |
| Repaired [252a3e103][names] | [Apply Names replaces A1 with a local 29](applied-name.md) inside LET and LAMBDA. The sum stays at 58 instead of 76 after an edit. [Even `=A1`](applied-name.md#a-plain-reference-can-also-change) can stop following A1 when the sheet defines `Æther` and the workbook defines `Aether` | DNA Calc 4f0116bda |
| Repaired [252a3e103][names] | [Copy Sheet replaces the local definition of `Æther`](copied-local-name.md) when `Aether` refers to the source sheet. Editing the copy saves 94 instead of 58 even when the initial totals agree | DNA Calc c8f390707 |
| Repaired [b8e43959d][second] | [Renaming a tab and naming it back rewrites a formula](two-site-tabs.md). With `Kır` and `Kir` the sum becomes 22 instead of 40. [Copying and deleting `Kır`](two-site-tabs.md#copying-and-deleting-the-other-sheet-leaves-two-wrong-formulas) saves 1 and 8 instead of two 54s | DNA Calc 601581c5e |
| Repaired [b8e43959d][second] | [Calculate Sheet can displace the only Calculate Now](calculate-other-sheet.md). The other sheet still shows 40 instead of 52 after both runs finish. Paste Values saves 40 | DNA Calc b75e48f14 |
| Repaired [252a3e103][names] | [F9 substitutes 47 for 11](selected-name.md#f9-reads-47-instead-of-the-local-11) when you type `ÉTÉ` in `LET(été,11,ÉTÉ)` and press F9 before Enter. Using the displayed `été` gives 11 | DNA Calc 09f552d05 |
| Repaired [252a3e103][names] | [Function Arguments quotes STRASSE](previewed-argument.md#the-dialog-quotes-strasse) after a preview. The name `Straße` still points at 29, but COUNT gives 0 instead of 1. The original subtraction stays intact | DNA Calc 9433c0ba3 |
| Open | [Retrying Restore drops the workbook that just came back](recovery-retry.md) when the second file was temporarily unavailable | DNA Calc 8016095dc |
| Repaired [f580643eb][evening] | [Shifting cells erases a new entry where a formula once spilled](shifted-bird-count.md). Create Table above the counts also saves 11 instead of 40, even across a blank row | DNA Calc 76681e5c6 |
| Repaired [19a9f2394][night] | [Remove Duplicates clears only half a record](duplicate-bird-counts.md). The site disappears but its 38 birds stay in the saved total of 67 instead of 29 | DNA Calc 34206e4b0 |
| Open | [Menu Paste skips the new table](menu-price.md), clearing two cells in another workbook and overwriting a formula where Ctrl+V works | DNA Calc 879c2d2fa |
| Open | [Pasting a new price completes an old Cut in another workbook](old-cut.md), clearing two cells there and overwriting a formula here | DNA Calc 879c2d2fa |
| Open | [A quick Paste takes prices from the window opened last](quick-copy.md), overwriting a formula and saving 46 instead of 47 | DNA Calc df2690466 |
| Open | [A second Paste duplicates a price already moved to another workbook](spent-cut.md), overwriting a formula and saving 34 instead of 57, or 28 instead of 51 in a third window | DNA Calc df2690466 |
| Open | [Pasting one price erases the formula below it](one-price.md) after copying a column ending in blanks, saving 7 instead of 47 | DNA Calc 879c2d2fa |
| Open | [Paste swaps prices between grouped worksheets](sheet-prices.md) after reopening one workbook, saving 58 and 51 instead of 34 and 87. [Paste Link updates the wrong order](sheet-prices.md#equal-prices-hide-the-wrong-links) even when the prices start equal | DNA Calc 5af6e4300 |
| Open | [Breaking an unrelated link switches a table to last year's prices](table-year.md), changing 219 to 51. [New rows inherit the wrong year](table-year.md#equal-prices-hide-the-change-until-a-new-order) and [validation approves 40 against a limit of 17](table-year.md#validation-approves-a-payment-above-the-limit) | DNA Calc 073564bf3 |
| Open | [Editing a Notebook result deletes a formula in an inserted column](notebook-column.md) and saves 3 instead of 28 | DNA Calc 588c3093f |
| Open | [A PowerShell export writes the values on one sheet and their formats on another](split-table.md), changing an unrelated total from 29 to 46,060 | DNA Calc 588c3093f |
| Open | [An XLSB total of three prices reopens with just one](saved-rate.md), giving 20 instead of 58 when a sheet and workbook both define `Rate` | DNA Calc 8c25b1dd7 |
| Repaired [11da31b5c][january] | [Sort by Color moves the heading into the data](color-sort-heading.md) and a sighting into the heading, so one owl counts as zero. It can also sort the column beside the filter | DNA Calc c973b72f8 |
| Repaired [11da31b5c][january] | [Undo changes a length from 12.25 to 12](undo-length.md) after Clear Contents. The cell looks unchanged and the file saves 48 instead of 49 | DNA Calc e1bc5019f |
| Open | [A quick filter search sorts the rows and overwrites the heading](filter-keys.md), leaving the subtotal at 29 instead of 12 | DNA Calc 0f184a1ae |
| Open | [Paste Special with Add replaces 40 with 7](paste-add.md) when the copied formula is a fixed array, saving 7 instead of 47 | DNA Calc b0b87f6fe |
| Open | [A copied drop-down replaces a formula in the receiving workbook](group-payment.md) when two sheets arrive together, saving 10 instead of 20 | DNA Calc 727c33869 |
| Open | [Renaming a defined name leaves a drop-down writing through the old name](renamed-choice.md), deleting a formula and saving 3 instead of 44 | DNA Calc ad16559e5 |
| Open | [Reusing a tab name redirects a new drop-down](reused-tab.md), deleting a formula on a different sheet and saving 10 instead of 50 | DNA Calc 487f6c21b |
| Open | [Choosing Paid after inserting a row overwrites a formula](drop-link.md) and saves 4 instead of 70, even though the saved link is correct | DNA Calc 487f6c21b |
| Open | [Choosing a drop-down item overwrites a formula on the wrong sheet](drop-name.md) when a linked name contains a digit and a row was inserted | DNA Calc 278a68fb4 |
| Open | [A Notebook edit takes over a reused workbook name](notebook-name.md), changing a sum on another sheet from 99 to 3 | DNA Calc 588c3093f |
| Open | [Replacing blanks in B2:B3 fills cells outside the range](replace-blanks.md) and saves an unrelated total as 12 instead of 5 | DNA Calc 851ef0fbf |
| Open | [An exact search for a total also replaces a single price](find-total.md), saving 55 instead of 20 in the other cell | DNA Calc 8c25b1dd7 |
| Open | [Replacing a label removes the `@` that Find shows](replace-price.md), saving 110 instead of 38 in Classic and VBA | DNA Calc c5ae92db9 |
| Open | [Copying a price sheet redirects an existing order to the copy](live-price.md), saving the trial price of 75 instead of the live price of 23 | DNA Calc 8c25b1dd7 |
| Open | [A macro saves the last price it read through another workbook](chain-price.md), giving 51 instead of 219 even after a full rebuild. [Breaking the link freezes 51](chain-price.md#breaking-the-link-freezes-51) despite UpdateLink | DNA Calc 40ddd1ca1 |
| Open | [Save As sends a named price back to the previous file](previous-price.md), charging the old price twice and saving 310 instead of 510 | DNA Calc 09ef96409 |
| Open | [ChangeLink puts an order back on the old price list](change-price.md), saving 14 instead of 86 when the old workbook opened first | DNA Calc 1f5844236 |
| Open | [LinkSources hides a live price](hidden-price.md), so a macro approves 155 before the supplier changes the order to 365 | DNA Calc f892b84e0 |
| Open | [Moving a price to a new sheet leaves a linked order reading the old cell](moved-price.md), saving 58 instead of 34 when the cell is reused | DNA Calc 92633d1ef |
| Open | [A saved link keeps the old sheet names](added-link-sheet.md). Exchanging names swaps prices and saves 109 instead of 121. Adding a sheet can leave the total unable to recalculate without the source | DNA Calc 1f5844236 |
| Open | [A comment on a price name changes a reopened order from 129 to 0](named-price.md). Redirecting the name to [another sheet](named-price.md#redirecting-a-working-name-loses-the-new-price) gives 17 instead of 230, or to [another workbook](named-price.md#switching-price-lists-drops-129-from-the-total) gives 54 instead of 183 | DNA Calc e7eda5eba |
| Open | [The first save loses a linked price after a move to an existing sheet](saved-link-price.md), giving 0 instead of 34. With an unrelated [fixed array](saved-link-price.md#a-fixed-array-keeps-the-price-out-of-both-copies), both saves can lose the price | DNA Calc e7eda5eba |
| Open | [Undo restores a sale but leaves it out of another workbook's total](undo-linked-total.md), saving 20 instead of 51 | DNA Calc 851ef0fbf |
| Open | [Copying a due date in PowerShell moves it forward 1,462 days](table-date.md) in a workbook using the 1904 calendar | DNA Calc 588c3093f |
| Open | [A copied worksheet totals the archive instead of the current sales](copied-revenue.md) through a workbook name and reopens with 71 instead of 48 | DNA Calc 0354694cb |
| Repaired [5579646f2](https://github.com/DnaCalc/DnaCalc/commit/5579646f2b881f726711032c4d9b35acbf6bd61f) | [A copied worksheet still counts the original table](copied-bird-count.md) when another tab shares its name, reopening with 107 instead of 129. [A new row in a pasted table](copied-bird-count.md#a-pasted-table-passes-the-mistake-to-new-rows) inherits the mistake and gives 107 instead of 120 | DNA Calc 416aede20 |
| Open | [Writing Formula2 back doubles three prices instead of one](offset-price.md) with OFFSET, saving 110 instead of 38 | DNA Calc c5ae92db9 |
| Open | [Re-entering an INDEX total changes 24 to 76](index-total.md) when the zero that selects the range is in a cell | DNA Calc c5ae92db9 |
| Open | [A space in a sheet name drops both sales from a named total](quoted-sales.md), saving 0 instead of 46 with IFERROR | DNA Calc 487f6c21b |
| Open | [A copied order picks up the wrong price code](price-code.md) when only the letter case differs, saving a payment of 0 instead of 94 | DNA Calc 0f184a1ae |
| Open | [Copied rules keep the original workbook's limit](group-limit.md), so a macro saves a payment of 40 instead of 0 against a limit of 15 | DNA Calc 727c33869 |
| Open | [Writing a limit back unchanged takes the next row's limit](row-limit.md), approving 40 against 90 instead of checking against 17 | DNA Calc 402f727bf |
| Open | [Lowering just the maximum leaves the old one in force](new-maximum.md), saving 40 after a macro cuts the limit from 70 to 17 | DNA Calc 402f727bf |
| Open | [A macro approves 40 while its maximum stays at 17](pending-payment.md) in Manual, saving 40 instead of 0 even after Calculate | DNA Calc 402f727bf |
| Open | [Classic Sort calculates a moved amount in Manual](manual-sort.md), so Paste Values saves 50 instead of 100 | DNA Calc 2bba8acff |
| Open | [Fill Down and clipboard Paste calculate early in Manual](manual-fill.md), so a new total saves as 10 instead of 4 | DNA Calc 727c33869 |
| Open | [A text box linked to A2 shows and saves A3 instead](box-amount.md) after a row insertion, so a macro doubles 93 instead of 42 | DNA Calc c9239e7d0 |
| Open | [Reopening in Manual lets 77 through a Stop rule](manual-list.md) for a list of 2 and 4 or a maximum of 2, in XLSX and XLSB | DNA Calc 0534775be |
| Open | [Exporting a table hides a price error from SUM](table-error.md), giving 17 even when the source total is #DIV/0! | DNA Calc 588c3093f |
| Open | [OK in Function Arguments with no edit](empty-argument.md) turns a missing price into 12 and doubles an average, including on reopen | DNA Calc 8404e2875 |
| Open | [Selecting a second reference changes the wrong amount](second-selection.md) in Function Arguments and plots week numbers instead of sales in a chart | DNA Calc 0354694cb |
| Open | [Writing a formula back after a table rename drops all sales](table-let.md) and saves 6 instead of 51 when a LET name matches | DNA Calc 0354694cb |
| Open | [Confirming an add-in's previous selection turns a whole column into one cell](repeat-reference.md), changing a total from 182 to 7 | DNA Calc 8404e2875 |
| Open | [Naming one argument in PowerShell drops an amount](mixed-arguments.md), changing a sum from 178 to 3 | DNA Calc 588c3093f |
| Open | [An unused form makes a macro write 2 instead of 175](page-members.md) when its control and page names match an unrelated property access | DNA Calc 278a68fb4 |
| Open | [A blank discount fails a rule that admits zero](blank-discount.md), so a macro saves 0 instead of 80 with Ignore blank off | DNA Calc 402f727bf |
| Open | [Changing the second amount makes a macro skip the first](first-amount.md) when it reads the pair's Validation.Value, saving 0 instead of 12 | DNA Calc 402f727bf |
| Open | [Writing across a table heading skips the amount above it](header-write.md) and saves 20 instead of 70 | DNA Calc 278a68fb4 |
| Open | [Moving a Status card changes Previous](board-header.md) when a named list takes its headers from another sheet | DNA Calc 8016095dc |
| Open | [A note in INDEX changes a saved total from 3 to 16](index-note.md) when a macro writes back the formula it just read | DNA Calc 8404e2875 |
| Open | [Re-entering the text of XLOOKUP selects another amount](lookup-amount.md), saving 11 instead of 13 with no change to either range | DNA Calc 8404e2875 |
| Open | [Entering a What-if case writes back a cleared value](scenario-clear.md) when it was the last override on one sheet | DNA Calc 8016095dc |
| Open | [A copied checkbox points to 35 instead of False](copy-link.md) until the workbook reopens after a row insertion | DNA Calc 278a68fb4 |
| Open | [A copied checkbox moves from Paid to Due](copy-position.md) in the saved file after a row insertion | DNA Calc 278a68fb4 |
| Open | [Keeping a What-if trial changes its result from 75 to 36](scenario-fifth.md) because the view ignores the fifth input sheet | DNA Calc 8016095dc |
| Open | [The Model map saves a number that an error replaced](paused-recording.md) when the change happens within one tick | DNA Calc 851ef0fbf |
| Repaired [7b845bb04][batch] | [Growing a table drops an amount from an imported sum](reverse-table.md) when the range endpoints are reversed | DNA Calc 0737b2069 |
| Open | [A macro changes 25 kg to 227kg instead of 27 kg](shape-position.md) using a text box's own character positions after a pictogram | DNA Calc 278a68fb4 |
| Repaired [7b845bb04][batch] | [A SUBTOTAL entered under a table can switch columns](subtotal-space.md) and silently sum the wrong amounts | DNA Calc 846a73c0e |
| Open | [Classic sends a hidden amount to another program](visible-total.md) so the receiving total is 49 instead of 9 | DNA Calc ddf86ae38 |
| Open | [Copying a SUMIF total into an excluded row gives zero](sumif-copy.md) until Calculate, even in automatic mode | DNA Calc 8016095dc |
| Repaired [11da31b5c][january] | [Solver calls zero the maximum when the sheet already shows four](solver-spill-maximum.md). A sum over cells a spill can reach later also makes a reachable target look impossible | DNA Calc 4505ac9e8 |
| Repaired [11da31b5c][january] | [Goal Seek accepts 48 while the sheet still calculates 49](seek-length.md) after a format or worksheet copy. The file keeps 49 | DNA Calc 073e73bef |
| Repaired [f580643eb][evening] | [Select Current Array misses a count or includes the next one](current-array-counts.md). The same two cells total 33 but Paste Values can leave 13 or 130 after reopening | DNA Calc 60257dfb0 |
| Repaired [f580643eb][evening] | [Select Current Region stops at a visible count](region-counts.md). Starting at the first of three counts copies 11 instead of 60. [Filtering for 38 leaves 98](region-counts.md#filtering-for-38-leaves-98) because the filter takes 29 as the heading | DNA Calc bcb661bf9 |
| Repaired [f580643eb][evening] | [Ctrl-drag clears a cell where Copy Cells puts 29](fill-spilled-count.md) when a neighboring formula supplies one of two counts. The total reopens as 11 instead of 40 | DNA Calc e43000ac9 |
| Repaired [f580643eb][evening] | [Cutting a sum to the same address on another sheet changes 40 to 82](cut-named-offset.md). Adding the sheet name to an OFFSET argument does the same even on one sheet | DNA Calc 448c1aee7 |
| Repaired for [names][night] and [cell edits][evening] | [A what-if table keeps 30 when its formula gives 58](linked-trial.md) after changing a defined name in Manual. Paste Values keeps 30 after reopening | DNA Calc 0e06372fd |
| Repaired [19a9f2394][night] | [Three Calculate Now commands run twice in the active workbook](calculate-both-copies.md). Two identical copies reach 500 and 600. Switching the active copy reverses the answers | DNA Calc 644f7267b |
| Repaired [f580643eb][evening] | [The Finnish time shortcut enters November 1959 at 11:59](shortcut-time.md). All 1,440 minutes gave dates or a refusal. Typing a colon worked | DNA Calc c41695146 |
| Repaired [f580643eb][evening] | [COUNT skips the date entered by Ctrl+;](shortcut-date.md) under Croatian, Hungarian and Korean settings. The file stores text instead of a date | DNA Calc a9c41e37c |
| Repaired [f580643eb][evening] | [Changing the source of `#N/A` leaves a text length at 4 instead of 6](switched-error-length.md). A full calculation corrects the formula but the pasted number stays at 4 | DNA Calc e43000ac9 |
| Repaired [f580643eb][evening] | [Identical columns give different averages in the Total Row](matching-averages.md). With displayed precision on, the menu gives 12.5 and 13. [Count saves 0 for two observations](matching-averages.md#count-gives-zero-for-two-observations) until the row is hidden and shown again | DNA Calc bcb661bf9 |
| Repaired [0571b7d38][jan2], dc-v3ikr.53 | [A blank left by a shorter list blocks the filter menu and Reapply](filter-blank.md). Site 2 moves to the row with 11 birds. The refusal leaves the row with 29 visible. Save, reopen and reapply to get 11 | DNA Calc c3ee34ece |
| Repaired [f580643eb][evening] | [Reapply no longer recognizes a site code after reopening](saved-site-code.md). The cell still says `Plot_x2025_North` but the first count changes from 29 to 11 | DNA Calc 84d61c75d |
| Repaired [11da31b5c][january] | [Reapply moves an appended subtotal above the observations](appended-subtotal.md), saving 0 instead of 40. Reapplying again hides it | DNA Calc 935730e3e |
| Repaired [11da31b5c][january] | [Reopening before making a table keeps a sighting hidden](saved-filter-range.md), giving 11 instead of 40. Saving loses the original filter range | DNA Calc 935730e3e |
| Rejected: [Excel does the same](../codex-answers.md#saved-site-ordermd) | [Reapply reverses a custom sort after reopening](saved-site-order.md) when a site name contains a comma, changing the first count from 29 to 11 | DNA Calc 95af0946d |
| Open | [Classic saves the previous sort column](saved-sort-column.md) when the rows already happen to be in the new order | DNA Calc 2bba8acff |
| Open | [Reapply leaves 30 above 20 in a table sorted smallest first](reapply-sales.md) even though the saved sort column is right | DNA Calc 2bba8acff |
| Open | [The same filter on two tables leaves 48 instead of 5](second-filter.md) until the second filter is applied again or calculation is rebuilt | DNA Calc 8404e2875 |
| Open | [A page add-in disappears when passed through LET or LAMBDA](page-value.md) and IFERROR gives 0 instead of 47 | DNA Calc 588c3093f |
| Open | [A space changes which code a filter finds](filter-tilde.md), giving a subtotal of 12 instead of 24 with the right row count | DNA Calc 851ef0fbf |
| Repaired [5ce010bdf](https://github.com/DnaCalc/DnaCalc/commit/5ce010bdfab208c47a36f5a95274e2bfdc030da5) | [Ticking either 7 in a filter selects both](filter-code-ticks.md) when one is a number and the other is text. [Confirming a Wednesday filter without changes](filter-code-ticks.md#a-wednesday-filter-can-keep-monday) lets Monday through on Reapply, saving 40 instead of 29 | DNA Calc 09dd44037 |
| Repaired [7b845bb04][batch] | [COUNT gives zero for a named range across sheets](named-span.md) even when the direct reference counts four numbers | DNA Calc ef08af54e |
| Open | [Changing a caption changes the text of VBA code on reopen](form-caption.md) in a standalone Windows-1252 form | CalcForms 3c6bba2 |
| Open | [Pasting a table heading and formula together keeps the old number](paste-header.md) in manual mode if the heading is Total and the old formula uses SUBTOTAL | DNA Calc 8404e2875 |
| Open | [Reopening before deleting a column changes a new formula's result](moved-fixed.md) from 111 to 99 in manual mode | DNA Calc 851ef0fbf |
| Open | [Undoing an empty row changes a counter from 7 to 80](undo-iteration.md) when a program defers the first calculation | DNA Calc 2c1d3a83c |
| Open | [Cutting a formula to another sheet loses 62](cut-qualifier.md) and saves two sheet names on one reference | DNA Calc 8404e2875 |
| Repaired [7b845bb04][batch] | [An App checks a new quantity against the previous row's limit](entry-relative.md), storing invalid quantities or refusing valid ones | DNA Calc 6c40827c2 |
| Repaired [7b845bb04][batch] | [An App accepts a formula that breaks a fixed Stop rule](entry-formula.md) even when it refuses the same number | DNA Calc d8235ca46 |
| Repaired [7b845bb04][batch] | [Editing a numerator loses both array results and their total](array-ratios.md) because a previous-row division is refused as circular | DNA Calc 96f49e65d |
| Open | [Finding the next blank after B4 goes back to A1](find-after.md) instead of C1 when a macro searches by column | DNA Calc 851ef0fbf |
| Open | [Moving a paused clock breaks its next step](moved-clock.md) and formulas that read the tick give #N/A | DNA Calc 851ef0fbf |
| Open | [Selecting code 007 on the Board shows the task for 7](board-filter.md) and hides both tasks the overview counted | DNA Calc 851ef0fbf |
| Repaired [b8e43959d][second] | [A saved chart gives Robin's 37 to Wren](shortened-chart-counts.md) when a formula fills fewer rows. The file can keep old labels, old counts or both, even though the live chart agrees with the worksheet | DNA Calc 66102d6db |
| Repaired [f580643eb][evening] | [Insert Chart drops both selected counts](chart-spilled-counts.md) when a formula outside the selection fills them. A chart created before entering the formula plots both | DNA Calc 60257dfb0 |
| Repaired [f580643eb][evening] | [A new chart plots two counts but saves only one with the series](saved-chart-counts.md). Both numbers remain on the worksheet | DNA Calc 60257dfb0 |
| Repaired [19a9f2394][night] | [The worksheet says 7 but the saved chart still says 007](saved-chart-code.md) after editing a series name or category label in a reopened file | DNA Calc fd42fad4f |
| Repaired [75388e9f6](https://github.com/DnaCalc/DnaCalc/commit/75388e9f6c686fd6045426056dd8226d33fa1303) | [A chart keeps the old table rows](chart-table-rows.md) after an unrelated row insertion, omitting a new count or plotting one removed from the table even after reopening | DNA Calc 8c5e88cbc |
| Repaired [de37b6b88](https://github.com/DnaCalc/DnaCalc/commit/de37b6b8888e7d25855d7f90683f47bfbf6d495f) | [A sparkline keeps a peak of 97 after filtering it out or collapsing its group](sparkline-filter.md) even though the visible counts only reach 23 and hidden data is off | DNA Calc 09dd44037 |
| Repaired [b71c7dd8a](https://github.com/DnaCalc/DnaCalc/commit/b71c7dd8a6b62965ce7de946269eccd85f374037) | [Hiding one count moves later points to earlier dates](sparkline-dates.md) when the sparkline takes its dates from separate rows or columns | DNA Calc 4c6ce7aca |
| Open | [A sales chart reopens labelled Costs](chart-label.md) when the title or axis is linked after inserting a row on another sheet | DNA Calc c9239e7d0 |
| Open | [A sales chart loses both region names](series-pair.md) in the legend and all four column labels when the region comes from a second cell | DNA Calc 2bba8acff |
| Open | [A macro copies Chart Title from a chart headed Revenue](title-reader.md) when the file has the link but no saved copy of the heading | DNA Calc 2bba8acff |
| Open | [A macro drops kg from a label that still shows 12 kg](label-units.md) after only the source cells change format | DNA Calc 2bba8acff |
| Open | [Centering one label changes 25% to 0.25](label-position.md) beside 75% even though both still have the same percentage format | DNA Calc 2bba8acff |
| Open | [Deleting a blank row turns a falling sparkline into a rise](sparkline-sales.md) when the data is on a newly added sheet | DNA Calc 487f6c21b |
| Open | [A monthly Board total splits by time of day](board-month.md) into two January lanes with partial totals | DNA Calc 851ef0fbf |
| Open | [A pie groups exactly 25% with the amounts below 25%](pie-quarter.md) and shows 291 instead of 97 under Other | DNA Calc 2c1d3a83c |
| Open | [The Model map reverses a reinforcing loop](feedback-direction.md) by following an error fallback the worksheet never used | DNA Calc 851ef0fbf |
| Open | [A rising total gets a negative slope](rate-at-zero.md) at zero, with no warning in either direction | DNA Calc c10a5086e |
| Open | [SIGN and IFS give a slope of 165,140 at a jump](symmetric-jump.md) where the equivalent nested IF marks it doubtful | DNA Calc 2c1d3a83c |
| Open | [An IF result jumps from 4 to 12](numeric-condition.md) but its slope reads 7 unless the condition spells out the comparison with zero | DNA Calc 2c1d3a83c |
| Open | [An error in the first label hides a good What-if range](whatif-label.md) with no warning, even though the worksheet still holds both rows | DNA Calc 8016095dc |
| Repaired [7b845bb04][batch] | [Undo stops at a combined name removal and sheet visibility change](visibility.md) in a skin client | DNA Calc 30e6bf97d |
| Repaired [11da31b5c][january] | [Filter by Color refuses a fill from the next row](filter-extra-color.md) even though the arrow offers it and selecting the same row by value works | DNA Calc 935730e3e |
| Open | [A macro finds no sort fields in a reopened table](table-sort-key.md) and gets error 1004 when it reapplies the saved sort | DNA Calc 851ef0fbf |
| Open | [One blank amount stops a PowerShell table export](table-blank.md) even when the same module just imported those rows | DNA Calc 588c3093f |
| Open | [PowerShell refuses to export a table to Sales!C4](table-address.md) even though both C4 and Sheet1!C4 before the rename work | DNA Calc 588c3093f |
| Open | [A heading change stops a macro](header-suffix.md) when the next free name is the one being replaced | DNA Calc 278a68fb4 |
| Open | [A macro cannot read the last label a split pie counts](other-label.md) by index, even though its point returns the right amount | DNA Calc 2c1d3a83c |
| Open | [Duplicating a reopened worksheet puts a rectangle in front of its chart](copy-layers.md) and saves that order | DNA Calc 851ef0fbf |
| Open | [Appending a category to a chart label turns literal text into a live amount](label-literal.md) and saves the extra field | DNA Calc 851ef0fbf |
| Open | [Reversing the value axis hides the size of a change](reverse-bars.md) on line and stock charts, even after reopening | DNA Calc 2c1d3a83c |
| Open | [A doughnut chart gives Actual amounts the color of Budget](doughnut.md) in the keys beside the numbers | DNA Calc 278a68fb4 |
| Open | [A chart labels a one-cent minimum as zero](axis-cent.md) when the major unit is large | DNA Calc c10a5086e |
| Open | [A new chart loses dashed lines on its first save](line-dashes.md) while formatting after reopening keeps them | DNA Calc b15114349 |
| Open | [Minor gridlines on the category axis never appear](category-grid.md) even though the chart saves their color | DNA Calc b15114349 |
| Open | [A pie or doughnut ignores the plot's fill and outline](plot-color.md) while both colors remain selected | DNA Calc b15114349 |
| Open | [Inserting a column disconnects a view from its whole column](whole-binding.md) through Redo and XLSX reopen | DNA Calc 8016095dc |
| Repaired [7b845bb04][batch] | [A Forms button stops working when its text argument contains !](button.md) because the host changes the assigned macro | DNA Calc 30e6bf97d |
| Open | [Sorting moves a box that spans two rows](shape-sort.md) in only one of two equivalent XLSX representations | DNA Calc 8016095dc |
| Repaired [7b845bb04][batch] | [A text box shows an extra term in an equation](equation-repeat.md) when the separator also occurs inside the first equation | DNA Calc 019419f5a |
| Open | [Reopening a sheet changes a button caption](caption-space.md) so it no longer matches the cell that supplied the text | DNA Calc 278a68fb4 |
| Open | [BreakLink leaves the price list's full path in the XLSX](broken-path.md) even though the order lists no links | DNA Calc 1f5844236 |
| Open | [FORMULATEXT adds an @ before TYPE](type-ordinary.md) so an audit counts 20 characters instead of the recorded 19 | DNA Calc 2bba8acff |
| Repaired [7b845bb04][batch] | [SHEET returns #N/A for an uppercase accented name](sheet-case.md) that resolves as a worksheet reference | DNA Calc 846a73c0e |
| Open | [A subscriber still calls a stale subtotal of 8 calculated](missed-subtotal.md) after a second Hide in Manual, until Calculate gives 0 | DNA Calc ddf86ae38 |
| Repaired [11da31b5c][january] | [Pasting a fill leaves a sum marked Calculating](pasted-fill-result.md) in an idle workbook. Save omits the 12 still shown in the cell | DNA Calc ddf70ff07 |
| Repaired [11da31b5c][january] | [An unrelated edit hides a saved spill range from the grid](saved-spill-range.md) in Manual. Undo leaves it missing while the workbook still reports B2:B3 | DNA Calc 03e377297 |
| Open | [The workbook says a division by zero rises](undefined-response.md) when a client asks which way a result changes | DNA Calc 851ef0fbf |
| Repaired [2296bc9f3][tables] | [Alt+Q offers MAX for a formula that calls only AVERAGE](heading-help.md). It reads the heading `Max(cm)` as a call. Typing AVERAGE works. The calculation stays correct | DNA Calc fd02ae29d |
| Open | [The library benchmark edits the wrong worksheet](drive-sheet.md) and reads back the expected amount from that same wrong cell | DNA Calc 2c1d3a83c |
| Open | [A failed model run passes comparison](failed-rerun.md) when the output folder still holds answers from a previous run | DNA Calc 2c1d3a83c |
| Open | [Two files named scenario.json hide a changed answer](scenario-pair.md) or an entire missing workbook in system comparisons | DNA Calc 0354694cb |
| Open | [The save check stops at a required zero](saved-zero.md) before comparing the recalculated result in 13 recorded cases | DNA Calc ad16559e5 |
| Open | [The fuzzer compares a calculated number with a blank or zero](display-twin.md) and reports a data bar fault in eight recorded cases | DNA Calc 0534775be, ad16559e5 |
| Open | [The formula checker rejects a calculated IFERROR result](overflow-reader.md) that agrees bit for bit with Excel after full calculation | DNA Calc 0534775be |
| Open | [The formula checker rejects the correct branch of IF](tiny-if.md) when a tiny positive condition counts as FALSE | DNA Calc df2690466 |
| Repaired [7b845bb04][batch] | [The workbook fuzzer flags a correct table expansion](growth-check.md) as a broken reference | DNA Calc 0737b2069 |
| Repaired [7b845bb04][batch] | [The fuzzer rejects a fixed whole column](whole-reentry.md) because its displayed formula uses the recorded shorthand | DNA Calc d62ca0311 |
| Repaired [7b845bb04][batch] | [The fuzzer rejects a valid 33rd recalculation wave](wave-limit.md) even though the spill chain finishes correctly | DNA Calc 96f49e65d |

[batch]: https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc
[january]: https://github.com/DnaCalc/DnaCalc/commit/11da31b5c7795be03e29b6997f5bdc89b24977bd
[evening]: https://github.com/DnaCalc/DnaCalc/commit/f580643ebf865068d6eea6a7ed7e1891b1838888
[night]: https://github.com/DnaCalc/DnaCalc/commit/19a9f2394aaf637b15cd93aec986d7f4d7a8116c
[second]: https://github.com/DnaCalc/DnaCalc/commit/b8e43959d2b44070d57189fbcd13fd0b304af484
[names]: https://github.com/DnaCalc/DnaCalc/commit/252a3e103807b6b8b2d397467149f9c188ca8bcc
[jan2]: https://github.com/DnaCalc/DnaCalc/commit/0571b7d384a64a3753b68b3d6878f7ea4efd30bb
[tables]: https://github.com/DnaCalc/DnaCalc/commit/2296bc9f3db048d67d355c8e0bad3611d8ae7572
[ten]: https://github.com/DnaCalc/DnaCalc/commit/996e26f6ac6a0745b29f408348609dcf8b9dc634

## Calculation progress and parallel results

**Start with the rule, before looking for a bug.** In Automatic, any result marked current must agree with the latest inputs. Save Copy may leave out a pending result, but may not write a different answer. After the last edit or an explicit restart, calculation must finish with the same results as a fresh single-thread workbook.

The [TLA+ model](cases/Revisions.tla) starts with two counts of 11 and a cell choosing between them. After a first edit, it allows more edits, Undo, Redo, Calculate Now, one calculation turn, cancellation and Save Copy. TLC explored 10,054 states for four commands, allowing work to return late. Completion assumes enabled work gets a turn and a final cancellation gets a restart. [Lean](cases/Revisions.lean) proved that accepting only replies for the requested revision gives the right result in any order, provided each reply is correct for its own revision and at least one matches.

The [native replay](cases/handoff/revisions.rs) takes 1,443 distinct command sequences directly from TLC. It checks 68 formulas against all eight possible input combinations, using both fresh single-thread workbooks and integer arithmetic. It checks live cells after each command, saved results before recalculation and completed results before and after forcing another run. A turn or cancellation acts only when work is still pending. The model supplies commands, not actual thread timings. [Deliberate mistakes](METHOD.md#start-with-a-property-as-well-as-a-suspected-fault) test whether these checks can fail.

**No new failure in [4,329 trials per build](STATE.md#resume-here) on `8def31617` and `bb1909ac9`.** On each build all 1,177,080 calculated readings agreed. In 1,674 saves, all 44,880 stored results were current and 68,952 results were absent. [Manual mode](excel-questions/saving-birds.md) has a different rule.

**Cancel can also clear a waiting request.** On `bb1909ac9` the two finite budgets exercised 3,966 edits with work pending. Of 801 Cancel commands, 765 interrupted a calculation and 36 cleared an F9 that had yet to start. In a separate check, 336 trials ended paused. An explicit full calculation used workers on every restart and returned the right answers. The unlimited runs of the main replay recorded 98,124 worker evaluations on their final observed calculations.

**Calculate Sheet preserves a waiting Calculate Now.** [SheetRequests](cases/SheetRequests.tla) found that [two sheet calculations](calculate-other-sheet.md) could displace the one workbook request between them. [Lean](cases/RequestBalance.lean#L55-L86) predicted the same timing for longer calculations. After the [repair][second], all 40 short and 132 longer trials saved 52, including the 56 that used to save 40.

**Two identical copies now agree.** Before the [repair][night], [Requests](cases/Requests.tla) predicted [different run counts in the two copies](calculate-both-copies.md). All 40 three-request sequences and 294 longer trials matched the old model. DNA Calc now combines waiting requests in both copies. All 100 pairs agreed after the repair.

**One edit changed the work for one result from 14 name calls to 16,383.** The [benchmark](../../../tools/scale-suite/NAMES.md) predicted this from timings. We checked it against [DNA Calc's invocation records](../../../crates/calc-host/src/names.rs#L483-L512), adding the count beyond the first 1,024 records. All 384 counts matched [Lean's prediction](cases/NameVisits.lean) on `9a935e5e5`, including after Undo and Redo. The answers were correct. This explains a slowdown, not a permanent hang.

`Step_0` reads A1. Each of the next 13 names uses `IF(previous=1,1,previous+1)`. Changing A1 from 1 to 2 makes both the test and the chosen branch read the preceding name. Binding it once with `LET(term,previous,IF(term=1,1,term+1))` kept the count at 14. Reading the final name inside MAP over four rows took 65,532 calls. Moving the read outside MAP took 16,383. With the desktop budget of 64 evaluations, those two edits needed eight and two further calculation steps respectively. A step is not a time limit.

| Question | What we checked |
|---|---|
| Can a theme choice change the cells copied? | The Paste Special code suggested a missed row. [TLC](cases/ThemeRows.tla) predicted [a missed edit and a matching total](theme-rows.md#what-the-models-predicted-before-the-workbook-runs). [Lean](cases/ThemeRows.lean) showed how to repeat the pair. The sum stayed right with 64 wrong counts. |
| Can unchanged Enter switch a column without changing the count? | The display and input rules suggested a lost space. [TLC](cases/ShownField.tla) found [the switch that survives a rename and reopen](shown-field.md#the-counterexample-with-no-visible-change-in-the-counts). [Lean](cases/ShownField.lean) predicted the shortfall if new rows inherit it. The workbook lost 36 per new row. |
| Can both endpoints and the total hide every wrong count in between? | Reading the name lookup suggested the problem. [TLC](cases/RelativeBand.tla) found [the two edits that hide it](relative-band.md#what-tlc-found-after-the-first-worksheet-failed). [Lean](cases/RelativeBand.lean) showed why pairs can hide arbitrarily many errors. A sheet with 128 wrong counts still gave 3,770. |
| Can saving a good file again lose an untouched input? | The first clue was an old spill range in a pending file. [TLC](cases/ReleasedRows.tla) predicted [the second Save](released-rows.md#what-the-model-predicted). It missed 36 calculation timings. After measuring them separately, all 96 new trials agreed. [Lean](cases/ReleasedRows.lean) showed why the sum could stay right even when the average rose from 0.34375 to 22. |
| Can an overwrite leave both the target and the sum unchanged? | Code inspection suggested a gap and the workbook confirmed the overwrite. [TLC](cases/SplitGuard.tla) found [two ways to miss it](split-guard.md#what-the-models-found). [Lean](cases/SplitGuard.lean) predicted when both checks would miss it. All 132 such trials per build missed the next observation. |
| Can a fill that changes no numbers still lose data? | Replaying model-generated fills first exposed [the source hyperlink loss](link-copies.md#fill-right-can-remove-the-source-link). Code inspection suggested checking charts. [TLC](cases/FilterLine.tla) chose [a missed edit](filter-line.md#what-the-models-predicted). [Lean](cases/FilterLine.lean) predicted why any split between two visible endpoints would save every hidden chart. All 150 splits did. |
| Can two wrong rows still give the right sum? | Reading the editor suggested a lost space. [TLC](cases/PointColumn.tla) chose [two counts that trade places](point-column.md#two-wrong-rows-can-still-add-up) and an edit that exposes the error when all counts start equal. [Lean](cases/PointColumn.lean) predicted missed and multiplied edits across several columns. All 308 trials agreed. |
| Can one blank change which site shows a fall? | Code inspection suggested testing Skip blanks. [TLC](cases/SkipLine.tla) chose a paste that looks right until an edit. [Lean](cases/SkipLine.lean) predicted which two charts would disagree while their endpoints still add up. All [119 affected pastes and 357 controls](skip-line.md#what-the-models-predicted) agreed. |
| Does converting a figure preserve the cells it reads? | [TLC](cases/CardColumn.tla) found a later edit to an unused cell that exposed a moving row. [Native replay](card-column.md#what-the-model-caught-and-what-it-missed) also exposed a shift the model had missed. Even a fully fixed reference changed. |
| Can adding a row hide existing rows on another card? | Code inspection suggested [a conversion from text to number](card-visits.md). [TLC](cases/AddVisit.tla) predicted visits with no matching card. [Lean](cases/AddVisit.lean) checked the threshold at which two such additions hide even Owl's list. Undo brought it back. |
| Can two pastes into different groups change what you can enter later? | Code inspection suggested checking the destination. [TLC](cases/FilteredRules.tla) predicted 47 would pass despite the old limit of 30. [Lean](cases/FilteredRules.lean) predicted [reversing the pastes](filtered-rules.md#the-last-paste-sets-both-groups-limits) would reverse every decision despite identical counts. All 28 pairs did. |
| Can the first pair and the total both be right when Paste gets the order wrong? | The worksheet first showed [a skipped column supplying a result](pending-copy.md#what-the-model-found). [TLC](cases/PendingCopy.tla) then predicted that a single paste repeating the pair would exchange the last two counts. [Lean](cases/PendingCopy.lean) generalized the pattern. All 192 trials agreed. |
| Can Reapply change an already sorted list without an edit? | The [worksheet first showed a heading move](filter-heading.md#what-the-model-found). [TLC](cases/FilterHeading.tla) then found a different failure: sort one cell Z to A, the full list A to Z, then Reapply. The worksheet confirmed the reversal even after reopening. |
| Does one paste do the same as changing each table separately? | The [one-table search passed](paired-headings.md#what-exposed-the-failure). Code inspection suggested two tables. After the worksheet failed, [TLC](cases/PairHeadings.tla) exposed a switch hidden by equal counts. [Lean](cases/PairHeadings.lean) then predicted exactly which 60 of 294 three-table combinations would fail. |
| Can Save As put the old name in the new file? | Code inspection suggested it. [TLC](cases/FileText.tla) predicted [a zero after Save As](saved-file-name.md) before the first workbook run. A separate file reader got zero in all 153 affected saves. |
| Does it matter whether the Total Row is visible when a heading changes? | The native worksheet first showed [29 → 11 on one rename](total-heading.md#the-worksheet-showed-the-switch-first). The [TLA+ model](cases/TotalHeading.tla) then covered the orderings. All 240 visible totals switched columns. All 120 hidden totals kept the reference when shown again. |
| Does a formula keep reading a column that never left the table? | [TLA+](cases/ResizeCount.tla) found [type the heading, grow, shrink](resized-count.md#tlc-found-the-first-switch-in-two-steps). All 240 trials with the heading first ended in `#REF!`. All 240 with Resize Table first kept the reference. |
| Does the original survive deleting a copy? | The worksheet first showed [47 becoming zero](copied-table-address.md#the-worksheet-lost-the-reference-before-i-wrote-the-model). The [model](cases/CopyAddress.tla) explored deletion, rename and conversion. All 344 copies called `K3` broke the reference. After the repair all 688 trials kept it. |
| Can a table rename change what SUM reads? | [TLA+](cases/TableScope.tla) predicted [480 wrong totals](table-scope.md#tlc-found-a-one-command-failure) in 160 workbooks. In 135 cases the two totals agreed until a count changed. Exchanging the brackets moved the error to the other cells. |
| Does editing the displayed formula keep the workbook reference? | [TLA+](cases/BarName.tla) predicted [240 wrong counts in 720 histories](bar-name.md#three-commands-redirect-the-reference). In 30 the counts agreed until the next edit. Classic also changed the count on Enter without typing. |
| Can a blank left by a formula block a filter? | [TLA+](cases/FilterBlank.tla) predicted [Open, Edit, Reapply](filter-blank.md#the-shortest-counterexample-takes-three-commands). All 39 trials ending on a refused Reapply saved 29 beside the current site's 11. |
| Can Save keep results the workbook knows are stale? | [TLA+](cases/NameSave.tla) predicted all [112 save states](saving-birds.md#tlc-found-a-two-command-counterexample). Ordinary Save and Save Copy both kept the old 11 in 40 states. The same model predicted [100 saves with stale subtotals](saving-birds.md#a-filter-saves-40-for-the-visible-29) without cancellation. |
| Which sheet does a reference search after a rename? | [TLA+](cases/NameQualifier.tla) predicted all [240 command orders and starting conditions](name-qualifier.md#two-actions-suffice). The reference switched sheets in 160 before the [first repair][names] and none just after. [Excel set 32](excel-questions/name-qualifier.md) established that the reference should stay with the workbook from entry. All four updated cases kept 11. |
| Can navigation change the workbook? | [TLA+](cases/NameBox.tla) predicted all [512 four-command histories](name-box.md#a-zero-hides-the-new-reference). The Name Box added a definition in 175 before the [repair][names] and none after. |
| How many rows will Paste List replace? | [Lean](cases/PastedName.lean) predicted the list lengths and totals in [256 trials](pasted-name.md#each-duplicate-takes-one-more-row). The [repair][names] removed 768 misleading rows. All 2,304 remaining rows agreed with the formulas. |
| Which references still read A1 after Apply Names? | [Lean](cases/ApplyNames.lean) predicted the effect of changing A1 in [2,480 rewritten sums](applied-name.md#equal-opening-values-hide-the-error). Of 1,856 wrong sums, 928 had looked right until the edit. All 2,480 passed after the [repair][names]. |
| Can matching totals hide a changed name? | [Lean](cases/CopiedName.lean) proves when the first edit exposes an overwritten definition. In [512 copies](copied-local-name.md), 192 saved the wrong total before the [repair][names] and none after. |
| Can a formula name the right tab and read the wrong one? | [Lean](cases/TabLookup.lean) predicted which count a first-match lookup would read in [288 trials](two-site-tabs.md). The explicit sum doubled one count in 900 states before the [repair][second] and none after it. |
| Can a chart save old results after calculation finishes? | [ChartExtent](cases/ChartExtent.tla) matched all 517 [save histories](shortened-chart-counts.md). The file kept 173 stale series before the [repair][second] and none after it. |
| Can F9 use a name outside the call? | [Lean](cases/SelectedName.lean) identified 60 selections that depended on a parameter in 744 trials. After the [repair][second] F9 refused those 60 and the other 684 kept their answers. The [spelling repair][names] also eliminated 56 wrong [substitutions before Enter](selected-name.md#f9-reads-47-instead-of-the-local-11). |
| Can waiting for a preview change a formula? | [Preview](cases/Preview.tla) predicted 57 low counts in 62 timing patterns for subtractions with `#NAME?`. After the [repair][second] all 310 COUNT and 80 N trials agreed with direct entry. All 48 [spelling trials](previewed-argument.md#the-dialog-quotes-strasse) passed after the [follow-up repair][names]. |
| Can a calculation finish with an old table result? | [TrialDelay](cases/TrialDelay.tla) predicted [34 late answers in 120 edit sequences](linked-trial.md#a-name-edit-can-hide-a-later-cell-edit). After the [name repair][night] all 120 first calculations gave the current answer. |
| Does work finish when a spill needs a later formula? | [ArrayHandoff](cases/ArrayHandoff.tla) checks one chain of four formulas, all 24 orders, worker attempts and a return to the owner. With finite steps it allows one edit or cancellation followed by restart. Assuming enabled work continues to run, all 860 states satisfied freshness, completeness and eventual completion. Four deliberate faults broke those checks. |
| Can workers skip or double-claim a formula? | [WorkerSlots](cases/WorkerSlots.lean) proves unique coverage of every slot by the [32-cell claims](../../../crates/calc-engine/src/recalc.rs#L3584-L3672), bounds, progress and a sufficient condition for the counter not to wrap. This assumes ordered atomic claims and workers returning from their evaluations. It is a proof about the model, not the Rust program. |
| Can scrolling starve an off-screen formula? | While both classes remain eligible and A stays the oldest off-screen candidate, Lean predicts A on the eighth contested turn. The [evaluator trace](cases/handoff.rs#L90) agreed on all 256 ways to choose B or C for eight turns. |
| Can an interruption or nested call change the answer? | [Worksheet cases](cases/handoff.rs) check spill members and cleared cells, command endings, save and rebuild, recursive LAMBDA with a long inner calculation, and scalar batches around 32, 64 and 1,024. They reject stale or cached answers and bound the number of advances. |

**Four configured threads do not establish parallel execution.** The checks require worker entries in the execution trace on eligible runs. This shows dispatch, not simultaneous CPU use. The [engine](../../../crates/calc-engine/src/recalc.rs#L2709-L2717) uses the pool only with an unlimited budget. The [desktop](../../../apps/dna-calc-desktop/src/app.rs#L1172) and [wire session](../../../crates/calc-skin-host/src/wire_session.rs#L56) normally use finite steps (`dc-f4ueu.2`). Interruptions test those steps, not cancellation inside a worker join.

Run the [driver](cases/handoff.sh) from the checkout under test. On Linux we used Rust 1.94.1, Bash, jq, GNU coreutils, Lean 4.29.1 without extra libraries, Java 21 and [TLC 2.19](https://github.com/tlaplus/tlaplus/releases/tag/v1.7.4). Set `TLA2TOOLS_JAR` if the jar is not at `/usr/local/share/tla2tools.jar`.

```sh
bash docs/reviews/codex/cases/handoff.sh target/handoff
```

The driver checks three Lean files, two TLA+ models, eight deliberate faults and nine native tests. It saves the orders, predictions and counterexamples under `target/handoff/handoff.*`. The array orders specify worksheet layouts. The revision histories specify workbook commands. Neither specifies the engine's actual evaluation order. A timeout calls for investigation. These runs do not establish a wall-clock guarantee, general crash freedom or agreement with live Excel.

### Which rows contribute after two filters?

The [recorded rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L84-L85) says the last filter applied decides which shared rows pass. A collapsed group can still hide them. The [model](cases/VisibleRows.tla) varies the overlap from four rows to none. `L` and `R` toggle the filters, `H` toggles the group and `W` saves and reopens. [Lean](cases/VisibleRows.lean) proves that counts 1, 2, 4, 8, 16, 32, 64 and 128 give every subset a different sum.

**A deliberately broken model** keeps the rows rejected by the first filter too. Set `KeepOld = TRUE` in the copied configuration and TLC finds `L R`. With full overlap, L hides rows 2 and 4. R should hide 3 and 5 instead. The broken model hides all four. The subtotal would be 240 instead of 245. **DNA Calc passed.** The [separate replay](cases/handoff/visibility.rs) checks the hidden rows and four results after each command in every five-command history using both filters. It tries two tables and a table beside an ordinary range.

```sh
cases=docs/reviews/codex/cases
lean "$cases/VisibleRows.lean"
mkdir -p target/visible
cp "$cases"/VisibleRows.{tla,cfg} target/visible/
(cd target/visible && tlc -workers 1 -dump rows VisibleRows.tla)
VISIBLE_ROWS="$PWD/target/visible/rows.dump" bash "$cases/entry.sh" handoff::visibility::shared_rows target/visible
```

### Does each count follow its site through a sort?

Two sites have 11 birds each. Move one past the other, change the second count to 47 and change which sites qualify. The [model](cases/SortedPairs.tla) explores all six edit orders, both sort directions and all 15 nonempty subsets of four sites. It checks membership, order, the count beside each site and completion. [Lean](cases/SortedPairs.lean) shows why a sum misses any swap and a sum weighted by position detects a single swap of unequal counts.

Set `Drift = TRUE` in the copied configuration to deliberately move the sites without their counts. TLC finds `L R`: first change the sort key, then change the count. The first site now gets the second site's 47. **DNA Calc kept the pairs together.** On 27f4a7b22 the [native replay](cases/handoff/sorted.rs) checked all 180 orders, including 360 cancellations, Undo, Redo, a full calculation with 5,940 worker evaluations in total and a single-thread rebuild of each saved sheet. It compares a nested `SORTBY(FILTER(...),...)` with `SORTBY` over separate spills, checking both against TLC's predicted rows and empty cells. It cancels between steps, never inside a worker.

```sh
cases=docs/reviews/codex/cases
lean "$cases/SortedPairs.lean"
mkdir -p target/sorted
cp "$cases"/SortedPairs.{tla,cfg} target/sorted/
(cd target/sorted && tlc -workers 1 -dump pairs SortedPairs.tla)
SORTED_PAIRS="$PWD/target/sorted/pairs.dump" bash "$cases/entry.sh" handoff::sorted::paired target/sorted
```

### Which formula supplies B2 after a cancellation?

A2 fills across and B1 fills down. A switch determines which one reaches B2. Both initially give 29 there. [TLC](cases/Crossing.tla) chooses when to switch twice, change each starting count and define a missing name for B2. Each switch also reverses three lookups. [Lean](cases/Crossing.lean) shows why their sum misses a reversal and why repeating the first lookup twice can expose it. The model checks the two changing lookups, a fixed middle value, both repeats and eventual completion after the five edits.

**The [workbook replay](cases/handoff/crossing.rs) passed all 120 orders on both 2ed9a60e5 and b66f46f90.** It checks which formula fills B2, even when the counts agree. It compares `MAP` and five individual formulas with the model after rebuilding a saved copy at each edit, and checks the live result at completion, Undo, Redo and full calculation. On each build it cancelled 480 times between calculation steps. With the worker threshold lowered, the full calculations recorded 3,960 dependent evaluations on workers per build. This does not establish that `INDIRECT` itself ran on a worker.

Set `Miss = TRUE` in the copied configuration to keep treating the third name as missing. TLC finds `N V`: define the name, then change the vertical count. The model reads 29 instead of 61. As a separate check I fed the replay predictions from that faulty model. It rejected 199 in F3 after `H N S`. The real workbook gave 217.

```sh
cases=docs/reviews/codex/cases
lean "$cases/Crossing.lean"
mkdir -p target/crossing
cp "$cases"/Crossing.{tla,cfg} target/crossing/
(cd target/crossing && tlc -workers 1 -dump orders Crossing.tla)
CROSSING_DUMP="$PWD/target/crossing/orders.dump" bash "$cases/entry.sh" handoff::crossing::exchange target/crossing
```

### Can a count stay at 29 while its formula changes?

Six cells show 29. Replace a number with `=29`, replace `=29` with a number, and change `=11+18` to `=12+17`. Insert a row before the six cells. Shorten a three-cell spill to one cell and restore it. The sum alone cannot tell whether `ISFORMULA`, `FORMULATEXT` and `ISBLANK` still describe the right cells.

[SameCount](cases/SameCount.tla) starts from that property. TLC checked the location, formula information, spill and eventual completion in 5,806 states. Each edit order and its expected readings go into the [workbook replay](cases/handoff/same_count.rs). It checks five ways to read the cells: directly, with `BYROW` and with `MAP` over `INDEX`, using both a range and a name. [Lean](cases/SameCount.lean) checks why giving the second reading double weight exposes a switch that adding the first two misses.

**All 360 orders passed on 3c1c35be0.** The replay rebuilt a saved copy with one thread after each edit, cancelled 1,080 times between calculation steps and checked Undo and Redo. With the threshold lowered, the final full calculations recorded 11,880 evaluations of the 33 dependent formulas on workers. This does not establish that the array formulas ran on workers.

Set `Forget = TRUE` in the copied configuration to make the model keep the initial formula information. TLC rejects it after just `T`: replace the sum with another sum of the same length. As a separate check, feeding the faulty predictions to the replay failed after `I L`: G1 gave 783 instead of the stale 682. Neither failure was in DNA Calc.

```sh
cases=docs/reviews/codex/cases
lean "$cases/SameCount.lean"
mkdir -p target/same-count
cp "$cases"/SameCount.{tla,cfg} target/same-count/
(cd target/same-count && tlc -workers 1 -dump orders SameCount.tla)
SAME_COUNT="$PWD/target/same-count/orders.dump" bash "$cases/entry.sh" handoff::same_count::facts target/same-count
```

### Can an emptied table keep an old result after refilling?

Delete every data row from a table, put 47 in the new first row, change a separate input, press F9 and save a copy. Try all 60 orders in which deletion precedes refilling. [Empty](cases/Empty.tla) allows a [deliberate wait after deletion](../../../crates/calc-host/src/session.rs#L4967-L4999). Once calculation finishes, the reported sum and count must describe the current table. Rebuilding a saved copy must use its own inputs. [Lean](cases/Empty.lean) checks that the score separates the empty, original and refilled cases even when the other input changes.

TLC checked 171 states. [The replay](cases/handoff/empty.rs) passed 120 trials on `10abf90b0`, including 28 deletions with calculation active, 84 cancellations and 240 single-thread rebuilds of saved copies. Observed 2,040 evaluations of dependents on workers in the final full calculations with the thresholds lowered. The model describes the required results. Only the native trials exercise interruptions and workers.

Set `Frozen = TRUE` in the copied configuration to mislabel the old result as current on refilling. TLC rejects `D R` (delete, refill). Feeding the faulty predictions to the replay separately failed on `F S X D R`: D1 actually read 47 where the faulty model expected 42. Neither failure was in DNA Calc.

```sh
cases=docs/reviews/codex/cases
lean "$cases/Empty.lean"
mkdir -p target/empty-table
cp "$cases"/Empty.{tla,cfg} target/empty-table/
(cd target/empty-table && tlc -workers 1 -dump orders Empty.tla)
EMPTY_TABLE="$PWD/target/empty-table/orders.dump" bash "$cases/entry.sh" handoff::empty::refill target/empty-table
```

### Can a growing spill overwrite a fixed array?

A two-cell `SEQUENCE` starts at C1 or D1. Growing to four cells would hit the fixed array C3:D4. Even if the spill misses the formula cell C3, it must stop at the other column. The anchor must show `#SPILL!`, the second cell must clear, and the fixed array must keep all four results. Shrinking must bring the two cells back.

[Boundary](cases/Boundary.tla) tries 60 orders of two size changes, two independent count edits and a save. It starts at both sizes in both columns. [Lean](cases/Boundary.lean) checks a weighted sum that distinguishes a swap of the first two counts. TLC checked 2,484 states. With `Blind = TRUE` it modelled checking only C3 during growth. After just one size change D3 incorrectly became 13. When fed that faulty model's predictions, the [native replay](cases/handoff/boundary.rs) rejected 23 at D1 after the two edits, growth and Save. DNA Calc correctly returned `#SPILL!`.

**The replay passed all 240 trials on both 31541a0e6 and a9eceaee9.** Each run included 384 cancellations, 48 saves during calculation and 480 single-thread rebuilds of saved copies. With thresholds lowered, workers evaluated 4,080 dependents during full calculations. The model checks completion assuming a pending calculation eventually runs. Only the replay exercises actual workers and cancellation.

```sh
cases=docs/reviews/codex/cases
lean "$cases/Boundary.lean"
mkdir -p target/boundary
cp "$cases"/Boundary.{tla,cfg} target/boundary/
(cd target/boundary && tlc -workers 1 -dump orders Boundary.tla)
BOUNDARY_DUMP="$PWD/target/boundary/orders.dump" bash "$cases/entry.sh" handoff::boundary::grow target/boundary
```

### Can every intermediate save reopen?

**[The first failure was in the files](blocked-save.md#the-first-model-never-mentioned-a-file-range).** [Obstruction](cases/Obstruction.tla) changes which formula supplies B3 while both give 13. TLC generated 720 histories. The [native replay](cases/handoff/obstruction.rs) tested their results after edits, cancellations, saving and recalculation. On `fbb38d980` the live results agreed, but 120 intermediate copies would not open. All final copies opened.

Only then did [a second model](cases/BlockedSave.tla) include the saved range. It predicted a loss even if B3 lay outside the original range and calculation was cancelled before saving. [Lean](cases/BlockedSave.lean) showed how to expose the loss when both totals look right.

**[OneVisit](cases/OneVisit.tla) moves a typed 13 between two sequences and an empty cell.** All 3,840 final copies agreed. [304 intermediate copies lost the entry](blocked-save.md#moving-a-count-can-lose-it-even-when-the-number-stays-the-same). In 160 the cell still showed 13. [Run the checks](blocked-save.md#run-the-cases).

### Do all four readers follow a move?

[Readings](cases/Readings.tla) moves the counts twice and reuses a vacated range. **The first worksheet run exposed a sparkline reading the old cells.** The formula, name and regular chart followed the move. [TLC then found a short example with the same total](cut-readings.md#the-worksheet-exposed-the-mismatch). [Lean](cases/Readings.lean) checked how even the weighted sum of the dates can miss a displaced peak.

The [interrupted replay](cases/handoff/readings.rs) tried all 120 histories with and without cancellation. Only the sparkline disagreed, 620 times. The model that keeps its range fixed predicted all 1,200 observations. [Run both versions](cut-readings.md#run-the-checks).

## Follow-ups to recorded differences

All three cases passed on January 1 after the repairs to [SCAN](https://github.com/DnaCalc/DnaCalc/commit/0761021e890d0b9c105d6a83cd10c97d737608b1), [iteration](https://github.com/DnaCalc/DnaCalc/commit/4b42de8446b7d0a58f7a4b9feb8027cf6be06236) and [spill placement](https://github.com/DnaCalc/DnaCalc/commit/d964ab0764a2ed59e3cb614102183f4ca8de3610).

[SCAN gives 2 instead of 9 before a copy](pasted-scan.md). Restoring the numeric input brings the formula back to 9 but leaves the pasted number at 2 after reopening. This extends the [SCAN recordings](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#the-same-displayed-input-can-change-the-next-calculation) on DNA Calc 603d84bf3 and adds no separate count.

[DNA Calc reports convergence while two cells still change](fixed-array-convergence.md). With the total unchanged, one pass gives 21 and 29 instead of 25 and 25. This extends the [fixed array recordings](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#when-only-the-second-cell-keeps-changing) on DNA Calc 9dfabff33 and adds no separate count.

[A sum keeps 108 when its inputs are 101 and 47](spill-addition.md), even after reopening. This extends the [recorded spill problem](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#when-a-tiebreaker-refers-to-the-result) on DNA Calc 07b9703ac and adds no separate count.

## Waiting for Excel

The named OFFSET and linked table recordings answer part of each question. Of the five older questions at the end, only the trend question still awaits Excel in [master's register](../findings.tsv). The other four have repairs listed there and have not been independently rerun this round.

- [Can Excel recover an entry that blocks a spill?](excel-questions/saving-birds.md#can-excel-recover-an-entry-that-blocks-a-spill)
- [Does a fixed array change which rows get a formula?](excel-questions/filtered-rules.md#does-a-fixed-array-change-which-rows-get-a-formula)
- [Does Transpose change which rows get a single formula with All using source theme?](excel-questions/filtered-rules.md#does-transpose-change-which-rows-get-a-single-formula)
- [Does a sparkline follow its counts and dates?](excel-questions/shift-line.md#does-a-sparkline-follow-its-counts-and-dates)
- [Does Cut move a sparkline along with its formula?](excel-questions/shift-line.md#does-cut-move-a-sparkline-along-with-its-formula)
- [Does Delete move a sparkline along with the formula?](excel-questions/shift-line.md)
- [Does Enter keep a nonbreaking space in a table heading?](excel-questions/resized-count.md#does-enter-keep-a-nonbreaking-space)
- [Does INDIRECT move a relative whole column with the caller?](excel-questions/relative-band.md)
- [Can Excel recover a number or formula entered below a shortened spill?](excel-questions/saving-birds.md#can-excel-recover-an-entry-below-a-shortened-spill)
- [Does Excel recalculate the filtered subtotal on opening?](excel-questions/saving-birds.md#does-excel-recalculate-the-filtered-subtotal-on-opening)
- [Does F9 keep the local name when `été` becomes `ÉTÉ`?](excel-questions/selected-name.md#does-f9-keep-the-local-name-when-its-case-changes)
- [Can a sheet command displace a workbook calculation?](excel-questions/calculate-both-copies.md#can-a-sheet-command-displace-a-workbook-calculation)
- [Do two open copies advance equally on consecutive F9 presses?](excel-questions/calculate-both-copies.md)
- [Does a sheet-local name in OFFSET behave like a workbook name after Cut and reopening?](excel-questions/cut-named-offset.md#does-a-sheet-local-name-behave-the-same-way)
- [When does the second what-if table update after Undo or reopening?](excel-questions/linked-trial.md#does-an-undone-change-affect-the-next-calculation)
- [Does Skip Blanks keep the invoice note and internal link?](excel-questions/skip-note.md)
- [Does a blank source cell let someone type zero into a list?](excel-questions/list-blank.md)
- [Removing subtotals when an original sale has a formula beginning with SUBTOTAL](excel-questions/remove-subtotal.md)
- [Pasting into another workbook after changing the copied cells](excel-questions/paste-workbooks.md)
- [Right-dragging a trend from two numbers below 98 or 99 blank rows](excel-questions/trend-menu.md)

## Answered by Excel

- [Set 37](../codex-answers.md#entries-links-and-text-to-columns-answered-on-2-january-2027-set-37): [overwriting part removes the shared link](link-copies.md) in both programs. Excel confirms the repairs for [Ctrl+Enter](enter-rows.md), [pointing](point-column.md), [Fill Right](filter-line.md) and [Skip blanks](skip-line.md). [Text to Columns](split-guard.md) refuses part of an array even with Replace on. [Date overrides Text](excel-questions/split-guard.md#does-choosing-date-override-the-old-text-format). Excel finishes calculating before [Save](released-rows.md) in Automatic, so there is no comparable early save.
- [Set 36](../codex-answers.md#L138): [ordinary Paste](filtered-rules.md) skips filtered rows. Paste Special writes them, including Paste Values from the ribbon. DNA Calc treats the dialog's plain All as ordinary Paste. [All using source theme](theme-rows.md) is a separate choice.
- [Sets 34 and 35](../codex-answers.md#copied-tables-filters-headings-and-save-as-answered-on-2-january-2027-sets-34-and-35): [Paste across a gap](pending-copy.md) brings values. Paste Formulas brings formulas. Excel confirms the repairs to [filtered Paste](filtered-rules.md), [sorting a filtered list](filter-heading.md), [pasting two tables' headings](paired-headings.md), [copied table names](copied-table-address.md) and [totals](total-heading.md). With both headings present Excel writes `Birds[[Count ]]` for [the second column](resized-count.md). With only `Count` it refuses `Birds[Count ]`. DNA Calc accepts it. On [Save As](saved-file-name.md) Excel keeps the old name in the saved results until a change or recalculation. DNA Calc deliberately saves the new one.
- [Set 33](../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33): Excel changes 11 to 29 on [unchanged Enter](excel-questions/bar-name.md) when a tab and the file share a name. DNA Calc deliberately protects the reference while [FORMULATEXT](excel-questions/formula-bar-text.md) gives Excel's text. Excel also confirms the repairs to [copied tables](excel-questions/copied-table-address.md), [table renames](excel-questions/table-scope.md), [LET](excel-questions/let-workbook-name.md) and [Reapply](excel-questions/filter-blank.md). In [Manual](excel-questions/saving-birds.md) both programs mark old results. In Automatic Excel finished before saving in every recorded trial.
- [Set 32](../codex-answers.md#names-that-differ-in-case-only-answered-on-2-january-2027-set-32): Excel keeps the [workbook reference](excel-questions/name-qualifier.md) from entry. [Copy Sheet](copied-local-name.md), [Name Box](name-box.md), [F3](pasted-name.md) and [STRASSE in Function Arguments](excel-questions/previewed-argument.md) agree with the repairs. [Apply Names](applied-name.md) changes 40 to 58 inside LET in Excel. DNA Calc deliberately keeps 40.
- [Excel accepts `Kir` and `Kır` as separate worksheets](excel-questions/two-site-tabs.md) and keeps the references separate after saving.
- [F9 substitutes `#NAME?` for LET and LAMBDA names](excel-questions/selected-name.md) in the recorded formulas. DNA Calc gives a known value or explains why it cannot.
- [Function Arguments left references unquoted in COUNT](excel-questions/previewed-argument.md), but quoted them in UPPER and the second box of IF when they gave `#NAME?`. DNA Calc aims to keep references in all three.
- [TRIMRANGE with two trim choices](excel-questions/trimrange-spill.md) gives two errors on the sheet. The same expression inside SUM gives 11, as in DNA Calc.
- [After a name edit, H2 updates at the first F9](excel-questions/linked-trial.md#what-if-the-direct-change-is-to-a-name). The neighboring G2 can wait until the second F9 in Excel. DNA Calc deliberately updates both columns together in these cases.
- [A named range in OFFSET supplies the offset in the caller's row](excel-questions/cut-named-offset.md). Cutting to the same row on another sheet keeps the sum. An array constant gives a different result.
- [The second what-if table updates on the first F9](excel-questions/linked-trial.md) when the direct input changes, even after changing and restoring another input by hand.
- [A hidden Total Row follows a moved input](excel-questions/hidden-total.md). [Repaired](https://github.com/DnaCalc/DnaCalc/commit/10a924901537fce8fc1e642bd7615022b340f7ee) and checked again on January 1.
- [A time rounded to midnight belongs to the next day](excel-questions/midnight-filter.md). [Repaired](https://github.com/DnaCalc/DnaCalc/commit/10a924901537fce8fc1e642bd7615022b340f7ee) and checked again on January 1.
- [Cutting a formula keeps 26 and copies only the directly used names](excel-questions/cut-nested.md)
- [COUNT sees all three sheets through a name, but zero inside parentheses around the range itself](excel-questions/span-wrappers.md)
