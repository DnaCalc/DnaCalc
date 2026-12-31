# Linux guide checks

The pictures (`.png`) that the reports link to are not included here.

| Severity | Report | Reader impact |
|---|---|---|
| Data loss | [Copy erases the source list](extract-orders.md) | Copying two orders above the list erases all four originals worth 1,300 in C, Python, Node and C#. Even a search with no matches deletes the list. |
| Data loss | [South’s only ticket deleted](south-ticket.md) | Removing a repeated North ticket also erases South’s 2,250 in C, Python, Node and C#. Two lists print identically. Only the one with a conditional format loses South. |
| Data loss | [Eight hours overwrite three pay rates](shift-rates.md) | After deleting LastWeek and inserting a heading, HoursWorked changes to PayRate. C, Python, Node and C# print 136 instead of 1,960. Both payroll checks agree. |
| Data loss | [Approved charges erased](approved-bills.md) | After removing Estimate, clearing Offer wipes out 1,250 in Approved. C, Python, Node and C# print an 800 credit instead of 450 due. A row correction also credits the wrong item. |
| Data loss | [Dispatch warning deleted](dispatch-rule.md) | Removing two labels in B and C erases WAIT from D in C, Python, Node and C#. The saved order prints SHIP 10 with six in stock. |
| Data loss | [Approved loan offer deleted](approved-offer.md) | After a rename, deleting the previous offer removes the newly approved 9.25% rate. C, Python, Node and C# leave only the 2,666.07 payment. |
| Data loss | [South’s sales replaced by North’s](sales-link.md) | F2 then Enter changes a link without any typing. The terminal prints 300 or 500 instead of 400. Python, Node and C# also merge the two Sales.xlsx files even with full paths. |
| Data loss | [Bread released without inspection](bread-hold.md) | After sorting, recording Tea’s payment replaces Bread’s inspection hold with PAID - send in C, Python, Node and C#. A retained Python link also credits Bread with Tea’s 750. |
| Data loss | [Both payees left on each line](payee-marks.md) | Inserting cells above two payments strips both cancellations in the terminal, C, Python, Node and C#. Opposite instructions for 115 and 230 now print identically. Inserting a whole row keeps both. |
| Data loss | [Payment sent to the wrong account](other-engine.md) | After checking South, North’s C# application overwrites South’s 200 with 350. Each has its own engine. Both files pass diff. |
| Data loss | [Loan hold becomes Collect](payoff-hold.md) | F2 then Enter adds a single-month choice and releases a payoff of 3,044.77. The steps in C, Python, Node and C# already give that figure while the worksheet still says Hold. |
| Data loss | [Save erases a payment](older-window.md) | Ctrl+S in an untouched terminal window removes a saved 150. An idle loan App also replaces the newer 2,201.29 payment with 1,073.64. |
| Data loss | [Clearing one budget erases 13 entries](clear-branch.md) | With only South visible, Select Constants expands B3 to include hidden budgets, headings and every revision. Python and Node also erase all 340 in revisions. Five formulas pass diff. |
| Data loss | [January replaces February](february-bill.md) | Paste Formulas silently overwrites the quantity, price and discount. February prints at 425 instead of 740. Undo restores the inputs. |
| Data loss | [Later orders billed today](later-orders.md) | Sort after Visible Cells Only prints 2,600 due instead of 1,030. Cancelling leaves all six orders selected for Delete, including the hidden one. |
| Data loss | [Fill overwrites a hidden budget](hidden-fill.md) | Ctrl+D copies South’s hidden 200 into North or replaces it with 150. The printed total can look right even after the loss. Ctrl+R does the same with a hidden draft. |
| Data loss | [Undo changes the loan amount](undo-principal.md) | Ctrl+Z while editing a rate keeps the extra digit and reverses a saved principal. In the App with Apply it also changes the term from 16 to 30 years. |
| Data loss | [Locked payment replaced](loan-typo.md) | The terminal catches a typo in B4. CLI, Python, Node, C# and C entry save an annual cost of 3,300,000 and lose the payment formula. A formula for the amount also replaces PMT and both formulas pass diff. |
| Data loss | [One day billed as two](extra-day.md) | Pressing Enter twice on an unchanged App field moves the hire start back three microseconds. Both App modes print 750 for 1.00 days at 375. The grid preserves 375. |
| Data loss | [A shift becomes negative](finish-time.md) | F2 then Enter moves 23:59:59.800 to the start of the same day. The terminal saves −16 hours and pay of −1,200 instead of 600. Both formulas pass diff. |
| Data loss | [Arrival times erased](arrival-times.md) | F2 then Enter with no typing replaces four times with text in the Finnish terminal. The bonus drops from 75 to zero and all three formulas pass diff. |
| Data loss | [Invoice hold cleared](invoice-hold.md) | F2 then Enter turns a saved #CALC! or #SPILL! price into text. The same label remains visible but the bill prints 25 for transport alone and reports zero errors. |
| Data loss | [Error details disappear](error-details.md) | An edit to H10 disconnects four errors from their saved details, including a missing field name. All four still pass diff. |
| High | [Purchasing costs on a customer price list](cost-chart.md) | Opening on K2 makes the C++ sample chart costs from outside the print area. Both price tables total 7.75 and their text listings match. |
| High | [West’s price on South’s bill](south-price.md) | The C++ sample reads W when asked for 南. South is billed 150 instead of 1,500. Changing only West changes the formula returned for South. |
| High | [Bulk packs billed at a tenth of their price](pack-price.md) | The C++ sample cuts C35 to C3 at character 255. Reusing the returned formula gives 645 instead of 1,995. All 12 checks pass. |
| High | [Two items cost 2,015 instead of 215](import-tax.md) | Reusing the Office tax calculation in Node drops the rate type check. Imported text rates of 0 and 0.15 make the invoice 1,800 too high. VALUE worked in both hosts. |
| High | [Renaming the add-in doubles South’s freight](freight-name.md) | A duplicate download name stops the packed C# sample loading. The CLI saves 600 each instead of 900 and 300. All four formulas pass diff with that name. |
| High | [Tea and bread disappear from the bill](order-formula.md) | The recommended comparison and get miss a change to the only formula. Ten teas take one copy from 300 to 1,050. The other stays at 300. Neither has a spill. |
| High | [A loan of 250,000 for 2.29 a month](imported-payment.md) | Python and JavaScript imports keep US settings. Using the German statement amount passes a 2,000 limit. The configured engine and worksheet both give 2,289.67. |
| High | [Seven hours paid for eight](shift-pay.md) | Writing back an unchanged Formula2 block drops pay from 1,200 to 1,050 in C, Python, Node and C#. The eight-hour check still says TRUE. Value2 kept all 16 shifts correct. |
| High | [Two units billed as seven](north-units.md) | Pasting the same table formula links South to North. South’s bill changes from 450 to 300 and then to 900. Fill Across Worksheets changes both other branches in four libraries. |
| High | [Transfer approved without enough cash](cash-transfer.md) | Consolidate adds 800 to cash when it cannot classify a fund. C, Python, Node and C# print PAY for 1,500 with only 1,200 available. Reversing the source order stops the operation. |
| High | [Noon payments charged late fees](noon-fees.md) | With only dates showing, AutoFill changes 18:00 to midnight and adds 225 in fees. Explicit Fill Days also drops the visible time in C, Python, Node and C#. |
| High | [Last loan rate left out](rate-stop.md) | Stopping at 11.50% ends the series at 11.25% in four libraries. A payment of 2,666.07 misses the comparison and the loan passes a 2,650 limit. |
| High | [25 bolts instead of 25,000](bolt-quantity.md) | Advanced Filter retains the old scale on a blank form. C, Python, Node and C# print MATCH. The project’s recorded Excel case resets the destination to General. |
| High | [East billed for West’s orders](second-extract.md) | Reusing F1 for Advanced Filter changes only the branch. C, Python, Node and C# print 800 instead of 500. Naming the three headings refreshes every field. |
| High | [West’s sales credited to East](west-till.md) | Subtotal labels 1,610 from West 07 as East 07 in C, Python, Node and C#. If both regions use 07, East gets all 2,185. Direct formats keep them separate. |
| High | [Two estimates billed before approval](draft-charges.md) | Replacing only the rate turns two Text entries into formulas. C, Python, Node and C# print 1,275 due. Updating the same entries as a list or with CLI set keeps 75. |
| High | [Tomorrow’s milk billed today](tomorrow-milk.md) | Removing branch subtotals makes a previously hidden delivery visible. C, Python, Node and C# print 1,500 due instead of 1,050. Repeating Subtotal also adds the 450. |
| High | [Old share price on a new statement](old-balance.md) | Text to Columns skips an unavailable quote in C, Python, Node and C#. The statement prints 700. Clearing the destination first gives HOLD. Paste Values flags row 3. |
| High | [Two payments missing at year end](year-receipts.md) | Naming the default number separators turns dates into text in C, Python, Node and C#. Both copies print the same three payments. One asks for 950 again. |
| High | [All paid but 3,000 still due](paid-again.md) | A blank in Paid makes AutoSum count three charges and one payment. Posting the missing receipt leaves 3,000 due. Entering the full range keeps the account settled. |
| High | [North’s order on South’s invoice](branch-invoice.md) | Sorting from one charge moves Milk past the filter and puts 600 due on both invoices. Selecting the whole filtered range keeps North at 4,350 and South at 2,450. |
| High | [Sorting reduces a bill to zero](sort-bill.md) | C# puts product names under Due. Sorting largest first switches 4,500 due to 60. Explicit xlSortColumns agrees with C, Python and Node on 4,500. |
| High | [Four units of milk go unbilled](unbilled-milk.md) | F2 then Enter on an unchanged formula leaves the next order outside the table. The terminal, CLI and four libraries save 1,135 instead of 1,735. Three more orders leave the bill at 1,135 instead of 2,700. |
| High | [Delivery alone settles the bill](goods-preview.md) | The Python and Node previews skip 1,500 in goods supplied as a named argument. The PDF says PAID after 75. Direct SUM and the same formula on the sheet give 1,575. |
| High | [Half payment releases the order](deposit-release.md) | Typing 1,000 in the App changes a numeric name to text. The PDF says RELEASE with 1,000 still due. The same input backed by a cell keeps HOLD. |
| High | [Equal loads billed 2 and 2,000](load-share.md) | The Linux C# example reads one of two equal weights as a thousandth of the other when it comes from TEXT. The total is right and seven formulas pass diff. VALUE restores equal charges of 1,001. |
| High | [Overpriced quote marked SEND](quote-warning.md) | The worksheet flags two loans. Reading the red warnings in C, Python, Node or C# misses both. A fallback catches one and still releases a payment 376.41 over the limit. |
| High | [Rush deliveries approved over budget](rush-loads.md) | Moving Rush in the terminal changes HOLD at 1,400 to ORDER at 800. Shifting three cells down prints ORDER at 600 in C, Python, Node and C#. The limit stays at 1,100. |
| High | [Loan comparison overcharges by 376.41](table-rate.md) | With RATE_FOR registered, score 712 gives 2,289.67 on the sheet and 2,666.07 in its Data Table. The same comparison drops 90 in tax with the Linux add-in. |
| High | [Red refunds become a positive 510](red-returns.md) | Filtering on the red 65 saves a black font filter. The other red refund disappears. Filtering on Return gives −215. |
| High | [An extra hour on a three-hour hire](hire-hour.md) | Showing a saved 10:00 finish changes 450 to 600 in C, Python, Node and C#. Both invoices still show 07:00 to 10:00. |
| High | [A paid bill changes behind the Invoice tab](paid-sheet.md) | Go To leaves only Invoice in the tab bar. The terminal shows 600, the hidden paid bill changes to 600 and the current invoice prints at 400. |
| High | [A refused change hides the target](sales-axis.md) | After error 424 in C, Python, Node and C#, West’s 420 in sales covers its 900 target. The saved chart has a second scale. Both totals pass diff. |
| High | [Paid branch back on the chart](paid-branch.md) | Filtering to Due puts 430 against North and 750 against East. The table says East and West. The same shift moves all three remaining quarters in the sample when headings come from another sheet. |
| High | [30 pallets at the wrong bay](bay-labels.md) | A formula for the middle label reverses the other two. Python, Node and C# print eight pallets for Bay 1 beside a table showing 30. Creating the chart first preserves the assignments. |
| High | [Wrong order marked SHIP](dispatch-chart.md) | Delete Red in the terminal and the chart gives Blue’s SHIP to Gold. The same page says WAIT for 30 units with six in stock. Undo restores the labels. |
| High | [Cash payment over the limit](cash-warning.md) | An unused share price drops HOLD from a cash list. Print directs payment of 675 instead of 75 after a second limit falls. Putting the same test in a cell stops the print. |
| High | [Payment hold reversed in print](payout-hold.md) | Paste Transpose prints 350 against a limit of 300 and marks both allowed payments HOLD. In each of two sweeps, 58 of 64 printed lists had a wrong label. |
| High | [Milk price review misses South](milk-review.md) | Select All Dependents marks the unchanged tea bill. In Python, Node and C# updating the bills identified by the same check leaves South at 600 after its total rises to 1,000. |
| High | [Four charges billed twice](linked-subtotal.md) | Subtotaling orders in a second open workbook prints 810 instead of 405. A filtered branch gets 405 instead of 175. A link to the source total works in C, Python, Node and C#. Excel behaviour unverified. |
| High | [Both accounts billed in full](year-bills.md) | With no date formula, changing the year to 2027 doubles 1,000 in charges to 2,000. SUMIF groups two text codes that XLOOKUP and equality keep separate. All four languages agree. |
| High | [Five payments after payoff](paid-off.md) | For six months at zero interest the guide’s loan planner prints eleven payments of 1,000 beside Total paid of 6,000. The App ends at −5,000. A one-year loan stops a payment early. |
| High | [Twenty units against a limit of six](order-cap.md) | Copying a working lookup into a Stop rule approves 1,500 for twenty units. The same lookup flags the excess in red. Referring to the cell enforces six. |
| High | [New price left off the bill](catalogue-row.md) | Setting the product first prints 250 for ten teas marked 65 each. Reversing the same two writes prints 650. Explicitly adding the table row first keeps the new price. |
| High | [Ten teas go unbilled](fallback-price.md) | A default price in E2 leaves the invoice at 275 even when the tea line prints 500. With E2+0 it reaches 775. Direct calls in four languages agree on 775. Excel behaviour unverified. |
| High | [Adding bread removes the milk deposit](crate-deposit.md) | The printed bill falls from 250 to 175. XLOOKUP drops the second charge on all 57 multi-item orders. Separate lookups keep all 63 bills correct. Excel behaviour unverified. |
| High | [Three teas for free](tea-order.md) | After saving a milk order, switching to Tea prints zero instead of 195. Python, Node and C# also give zero with the price list still open. An unrelated sum of all prices keeps the right amounts. |
| High | [A quarter missing from annual sales](chart-quarter.md) | South’s worksheet refuses the year. The chart gives Python, Node and C# a blank first quarter and each report prints 37,900. The file matches one made from a genuinely empty quarter. |
| High | [Unavailable share priced at zero](share-zero.md) | The source refuses a share price and its total. Python, Node and C# link a numeric zero, count three values and print 140. All six formulas pass diff. An ordinary #N/A keeps the statement on hold. |
| High | [Old price on a new order](open-price.md) | Python, Node and C# save and print 450 for three units after a linked price rises to 250 each. Even a full calculation leaves the old amount. Reading the heading through Range first gives 750. |
| High | [Archive uses old prices](archive-price.md) | Two byte-identical CLI outputs pass diff at 600. On refresh the one in Archive follows the old price list and prints 300. Keeping the copy beside its source preserves 600. |
| High | [Cancelled charge returns](cancelled-charge.md) | Saving an untouched invoice in the terminal puts assembly back on the bill. The file says 225 due while print gives 75. A TRUE flag keeps the cancellation. |
| High | [Collect 225 on a bill for 75](collection-amount.md) | After crossing out assembly and recalculating, Python, Node and C# still copy 225 to the collection line. A full calculation before reading gives 75. Excel behaviour unverified. |
| High | [Holiday pay halved](holiday-pay.md) | Even with a 60-second wait, IFERROR takes the ordinary rate and pays 750. Both formulas pass diff. Putting the same one-second add-in call in an unused cell brings pay to 1,500. |
| High | [Printed order loses its tax](printed-tax.md) | With the guide’s Office add-in explicitly supplied, get and diff confirm 690. Print gives #NAME? or quietly bills 600 with a fallback. |
| High | [South’s rebate on North’s report](hidden-rebate.md) | The filter removes South’s 200 from the printed subtotal. A second page still gives away its rebate of 45, absent from the text listing. |
| High | [Dispatch hold missing](dispatch-hold.md) | The Linux CLI prints Blue’s 20 units without the open instruction to hold for a deposit. At end of sheet prints it on page two. |
| High | [North reports South’s closing total](hidden-till.md) | After Visible Cells Only, AutoSum from below prints 260 instead of 310. Changing only hidden South to 400 changes North’s report to 400. |
| High | [Missing day counted as waived](missing-day.md) | C# Value2 turns a blank into zero. The daily average drops from 210 to 140 and the invoice prints 420 instead of Hold. |
| High | [Wrong product’s trade price](trade-price.md) | XLOOKUP takes the guide’s flat C# array as a row. Product 102 gets 101’s trade price of 75 instead of 400. An explicit column restored the order from 225 to 550. |
| High | [Missing price turns into a credit](error-credit.md) | C# Value2 saves #N/A as a charge of 42 or a huge negative number. The invoice prints 257 or −2,146,826,031 instead of Hold. |
| High | [Receipt in the wrong currency](receipt-currency.md) | Copying the local display format prints USD for an order marked EUR. The standard format keeps EUR in Python, Node and C# across five regions. |
| High | [Rand payment changes to dollars](rand-payment.md) | Apply Currency Format prints dollars beside two copies in rand. The receipt counts no payment and leaves 2,289.67 due. The same happens with pounds. |
| High | [A dollar payment becomes pounds](payment-pounds.md) | Assigning B4 its own NumberFormat in Python, Node or C# saves £2,289.67 beside two copies still in dollars. Only the symbol changes in print. All three formulas pass diff. |
| High | [Statement in the wrong currency](statement-euros.md) | French Canadian and two Swiss settings print euros. The CLI, Python and Node save 1,200 due after a payment of 150. |
| High | [A full payment ignored](receipt-text.md) | In six locales the terminal copies the exact statement amount to Paid but still bills 1,200. VALUE cannot read the currency text either. |
| High | [Overnight pay more than doubles](night-pay.md) | The Finnish terminal copies 22.45 and 06.15 as decimal days. Pay rises from 562.50 to 1,260. Of 1,440 times, only midnight survives this text transfer. |
| High | [Two shifts lose 18 hours](lost-hours.md) | With .000 on each entry, the terminal sends 30:00.0 twice. The new timesheet prints 75 for 19 hours of work worth 1,425. All four formulas pass diff. |
| High | [Two old hours billed again](last-shift.md) | Pasting three days of hours between terminals leaves the last old shift in place. The invoice prints 375 instead of 225. Including the day labels clears the shift. |
| High | [Two receipts recorded as 599](second-receipt.md) | Pasting 149 then 150 reuses an earlier charge formula. The terminal prints 1 due instead of 301. Increasing the order also increases Paid. |
| High | [Copying sales destroys budgets](copy-destination.md) | Python, JavaScript and C# overwrite 80 and 120 in the source while the intended destination keeps its old figures. |
| High | [A held refund moves to the bank](held-refund.md) | After narrowing the selection, Cut refuses the visible rows. Paste still clears all four refunds and prints 890 including a hidden 550. Escape then Copy transfers only the cleared 340. |
| High | [Find edits the wrong branch](find-order.md) | After Visible Cells Only, Find selects a hidden order 410. Pressing Right and entering 175 changes South. North still prints at 350 instead of 325. |
| High | [March payment changed in April’s list](hidden-march.md) | Reapply hides a receipt but leaves its amount active. Typing 350 adds 100 to March. Pressing Down first reaches the visible April receipt. |
| High | [Typing over hidden sales](hidden-entry.md) | Enter and Tab inside a filtered selection put North’s next correction into South’s hidden row. Down kept the original 200. |
| High | [Hidden budget overwritten](hidden-budget.md) | North’s second revision replaces South’s hidden 200 with 60. The terminal gives no overwrite warning. Both formulas pass diff. |
| High | [Hidden estimate overwritten](hidden-price.md) | ActiveSheet in Python, Node and C# points to a hidden price that cannot be activated. Saving 175 leaves the only visible and printed price at 150. |
| High | [Writing to the wrong sheet](wrong-tab.md) | B1 overwrites the loan amount after adding Notes, then points to Notes on reopen. |
| High | [Draft correction changes a paid bill](reused-book.md) | Closing a setup book gives both invoices the full name Book2. Python, Node and C# update the paid charge from 750 to 1,750. |
| High | [South’s correction goes to North](activate.md) | Activate succeeds on South.xlsx but the next Range edit charges North 2,500. Using South’s worksheet works in Python, Node and C#. |
| High | [Wrong monthly file](monthly-files.md) | Looking up the active Sales.xlsx by name changes January’s total to 2500 while February stays at 2000. Full paths worked. |
| High | [Invoice heading overwritten](active-cell.md) | Python, JavaScript and C# write to A1 when the saved selection is B3. The Linux C example reaches B3. |
| High | [Failed macro replaces report](partial-macro.md) | A run that stops at a prompt overwrites the last complete file. Retrying from its output counts the first edit twice. |
| High | [Worker cleanup blocks a save](worker-save.md) | Python and C# refuse the save but let the worker close the workbook. The owner cannot retry and the file retains 100 instead of 250. |
| High | [Pending rate becomes an interest-free loan](interest-free.md) | A bare return in C keeps the quote at Review. Python and JavaScript save 1,041.67 a month even with ISNUMBER or IFERROR. C# null does the same. An explicit #N/A works in all four languages. |
| High | [FALSE marks both invoices paid](paid-words.md) | Testing the exported words directly in JavaScript saves zero due. Python and C# reject the text. Worksheet IF keeps 875 due in all three. |
| High | [Unpaid 750 disappears](optional-paid.md) | A Python function with an optional payment flag receives text “0” and treats it as paid. Checking for blanks separately and using bool kept 750 due. |
| High | [Pending receipt counted as paid](pending-receipt.md) | C# Call with an object array gives 700 for 400 paid. With the guide’s four numbers SUMPRODUCT gives 160 instead of 15. Casting the array to object keeps it together. |
| High | [A date counted as cash](date-receipt.md) | With a single FILTER match, direct SUM records 46,380 for a text note. The same formula gives zero in Python, Node and C# workbooks. |
| High | [Typing Milk orders Ice](ice-order.md) | A Stop list takes the second letter as a choice. Even Escape leaves Ice at 500. Choosing Milk with the arrows or typing in the grid gives 2,199. |
| High | [Delivery charges lost on paste](collection-line.md) | The terminal App drops the second line of an instruction or adds quotes around a pipe size. The grid keeps both charges, printing 125 and 375 instead of 25 and 85. |
| High | [Different fees for equal hours](round-hours.md) | Two sessions both show 2.50 hours. An integer parameter receives 3 and 2, saving 750 instead of 900. The same conversion accepts 6.5 cases against a limit of six. |
| High | [All four vouchers flagged](voucher-check.md) | COUNTIFS finds every amount in the redemption list. Reversing the check flags all €1,650 as unknown. VALUE clears the discrepancy in five regions. |
| High | [Nothing due in December](december-due.md) | Five German cutoff labels make COUNTIF and SUMIFS return zero. December prints zero alongside 7,800 using DATEVALUE. The numeric dates work for all 2,562 checks. |
| High | [March and April payments trade places](march-receipts.md) | Writing back three date strings through Value2 in en-GB turns two into different dates. Python, Node and C# print 325 late instead of 1,275. Paste Values kept the right total. |
| High | [Due dates swap day and year](overdue-dates.md) | Apply Date Format sends 4 March 2027 as 4-3-27. Japanese and Korean terminal paste mark 1,200 overdue and change 353 of 365 dates in 2027. |
| High | [A holiday moves back a century](holiday-year.md) | Both dates print as 31-Jan-30. Terminal text, Python and Node copy a 2030 office closure as 1930 and charge 75 for an on-time payment. Internal paste keeps 2030. |
| High | [Refunds turn into charges](refund-sign.md) | Flash Fill splits POS--65 at the minus sign without the expected preview. The terminal and Python print 795 due instead of 505. Escape leaves both charges in place. |
| High | [A late fee for paying on time](weekend-fee.md) | Direct WORKDAY in Python, Node and C# puts a 1904 invoice’s deadline on Sunday. The saved bill charges 75 for a Monday payment. The workbook method gives Monday and no fee. |
| High | [Weekly fee lost](weekly-fee.md) | Confirming 40 hours in the terminal changes the last bit of the stored duration. XLOOKUP returns zero instead of 800 while the sheet still says the hours match. |
| High | [Invoice linked to old prices](linked-bill.md) | Inserting a column between Copy and Paste Link changes 1,380 due to 1,060. A later price increase leaves the bill at 1,060 instead of 1,455. |
| High | [Draft prices on the bill](point-price.md) | Left skips the hidden draft until a formula is started. The first amount looks right, then Fill Down bills 1,050 instead of 1,380. Up and Fill Right do the same. |
| High | [Freight overcharged by 210](freight-share.md) | F4 fixes only the last cell of a picked range. Fill Down and Fill Right both allocate 390 of a single charge of 180. Fixing each end separately works. |
| High | [A decimal place hides both sales](rate-filter.md) | Increasing the displayed precision of 15% and reapplying the filter prints zero visible sales. Selecting by either of two equal rates can give 150 or 65 instead of 215. |
| High | [The newest sale disappears](newest-order.md) | The invoice prints 450 instead of 825. The next sale brings back the first and disappears itself. Another filter sends a held order to the warehouse. Reapply Filter corrects both lists. |
| High | [Both branches claim all sales](filtered-autosum.md) | AutoSum below a filtered table prints 415 for North and 415 for South. Only 215 and 200 are visible respectively. |
| High | [One branch counted twice](branch-sum.md) | Python, JavaScript and C# add the same two ranges to 600 or 1,800 depending on the caller. Reading last month first gives 1,260 in Python and Node. Passing values gives 1,200. |
| High | [Fixed fee overwritten](names-fee.md) | In Python and JavaScript the first ID on Names silently replaces a named fee. Three entries cost 30 or 57 instead of 75. |
| High | [Only the first day counted](first-row.md) | A C# function taking double[] gets 250 from a three-day range. A two-dimensional parameter and worksheet SUM both give 1,350. |
| High | [Only one renewal updated](one-renewal.md) | A formula assigned to B1:B3 updates B1 alone in Python, JavaScript and C#. The saved bill comes to 350 instead of 450. |
| High | [Invoice formula saved as text](charge-text.md) | A formula entered in a Text cell leaves the total at 100 instead of 325 in Python, JavaScript and C#. In the CLI Budget example the charge is right but the printed subtotal can be 100 instead of 1,300. |
| High | [One unit over stock](extra-unit.md) | Entering six with five left passes Stop when the table grows. The terminal and five scripted routes save −1 left and an invoice of 825. Typing the same six again triggers Stop. |
| High | [Backorder warning skipped](backorder.md) | The terminal invoices ten units with six available. Warning and Information commit without a choice. CLI, Python, Node, C# and C also save 1,425. Stop keeps the original 900. |
| High | [Stock checked against the next order](stock-limit.md) | Paste Transpose accepts 10 Red with 6 available and refuses 16 Blue with 20 available. The printed warning moves to Gold with 16 to spare. |
| High | [Loan over the limit](loan-limit.md) | Apply accepts 275,000 against a 200,000 maximum and refuses 125,000 against a 150,000 maximum. Choosing South also offers and accepts North’s Milk for 90. |
| High | [Loan correction lost on Apply](loan-tabs.md) | Editing Principal on Results, then correcting Loan!B1 on Inputs saves 400,000 instead of 300,000. Using the same anchor twice keeps the correction. |
| High | [Expired discount still applied](expired-offer.md) | Application.CalculateFull keeps the original time and saves 100 for two units after expiry. Calculating the workbook saves 150 in Python, Node and C#. |
| High | [February payment counted early](old-cutoff.md) | After a date-system change Python, Node and C# save 1,200 due before January for a February payment. Full calculation and reopening give zero. |
| High | [Yesterday’s amount exported](collection-date.md) | In automatic mode the first Range read exports zero instead of 750 due today. Python, Node and C# also quote 310 from an unsupported price before the first calculation. |
| High | [Three loan drafts lost](grid-drafts.md) | Show Grid then Show App silently clears all three starred inputs. Apply leaves the payment at 1,073.64 instead of 2,219.82. |
| High | [Last loan edit lost](last-field.md) | The live App says Saved and exits with the new principal but the old rate. Confirming the final field before saving brings the payment from 1,610.46 to 2,201.29. |
| High | [A trailing zero multiplies the loan rate by 1,000](local-rate.md) | Passing the displayed 9,250% through Value2 raises the payment from 2,289.67 to 1,927,083.33 in Python, Node and C#. Entering the same text works. |
| High | [12% becomes 1,200%](percent-entry.md) | Repeating the typed digits 12 through CLI set or the Python, JavaScript or C entry calls changes the payment from 2,752.72 to 250,000. An explicit % worked. |
| High | [Rent falls to zero on opening](filename-rent.md) | With one workbook, the bare name Jan.xlsx gives zero rent in Python, JavaScript and C. A path to the same file gives 1,000. |
| High | [February billed as January](previous-rent.md) | CLI set and recalc write January’s 1,000 to February files. Both report zero out of date. Recalculating in place gives 1,400 and 1,250. |
| High | [Missing March payment](missing-march.md) | German dates leave 150 due instead of 400. In Czech, entering twelve displayed dates leaves 0 of 1350. |
| High | [Tax on regional text](typed-tax.md) | Python and C# save 0.18 instead of 180. With a decimal comma, C# also saves 187.5 instead of 1.875. |
| High | [Valid score rejected](filter-rate.md) | One FILTER match for 712 gives a fallback quote of 2,666.07 in Python and C#. Node and both controls give 2,289.67. |
| High | [Unavailable price dropped](discount-copy.md) | A C workbook flags an unavailable price. Reusing the returned cells gives a preview and a saved order for 450, exactly as if the price had been blank. |
| High | [Missing price treated as free](free-milk.md) | Even with ISBLANK after XLOOKUP, Python, Node and C# charge 261 for an order the sheet prices at 411. Testing the source first preserved the free item and the missing price. |
| High | [640 becomes 64,000](score-comma.md) | With German score text the C# example gives everyone the lower rate. JavaScript gives everyone the higher rate. Converting with VALUE first keeps the correct monthly payments. |
| High | [Quote without a score](missing-score.md) | JavaScript charges 11.5% for a failed lookup. When XLOOKUP returns empty text, Python also quotes 11.5%. |
| High | [The bill says zero and its explanation says 60](self-total.md) | When SUM includes its own cell, Python and Node show 60 in the preview and the last workbook step. The saved and printed bill is zero. |
| High | [Fifteen units missing from a quote](units-preview.md) | Setting A3 to `=3*5` gives 30 in the standalone example and 180 on the worksheet in Python, Node and C#. Both give 180 for the number 15. |
| High | [Last year’s tax rate](tax-column.md) | C, Python, Node and C# all preview 46,345 instead of 14,000 when the rate column is relative in a name. The same references used directly give 14,000. |
| High | [Next month’s price](next-price.md) | A named argument adds a sheet to Python and Node previews. Each month takes the next price, quoting 1,250 for an 800 quarter even after placing the formula. |
| High | [First day shows all receipts](last-row.md) | With ROW in a running total, Python and Node previews give 600 for every day. Placing the formula at each destination gives 100, 300 and 600, matching the sheet. |
| High | [Weekly preview reads expenses](weekly-preview.md) | With x and y defined by LET, the preview sums columns X and Y for 75. The identical formula in a workbook sums three sales for 600. |
| High | [Loan preview understates the rate](preview-rate.md) | Under en-ZA the same format displays 9,25% in a cell and 0.09% in a formula preview. Local format codes worked. |
| High | [Binding replaces results](bind-results.md) | The skinning guide permits overwriting the file, but binding an unrelated cell changes a stored result from 72.11 to 189.44. |
| High | [Rent hidden in a merged cell](merged-rent.md) | The guide’s CLI edit passes both formula checks, but the printed row shows only 1,200 for a total of 2,580. |
| High | [€30 prints as €30,000](printed-weight.md) | In the same German shell the terminal interprets `1,250` as 1.25 kg and print treats it as 1250 kg. Recalc saves both inflated results and diff accepts them. |
| High | [Expired discount returns in print](printed-quote.md) | A Python or Node quote saved at 450 prints at 300 in both PDF and PNG. In South Africa the CLI prices it two hours before the order. |
| High | [Loss and profit look identical](hidden-loss.md) | The App gives the same statement for −600 and +600 in both colour modes. The grid and PDF mark losses in red. An explicit minus sign survives. |
| High | [Euro order shown in dollars](invoice-currency.md) | A conditional format gives EUR 300.00 on the sheet and in print. Both the terminal App result and its table quote USD 300.00. |
| High | [Minus sign cut off](payment-sign.md) | The loan App shows USD 107,364.32 at 64 columns. At 80 columns the trailing minus is visible. The underlying amount stays negative. |
| High | [Reversed budget labels](reversed-labels.md) | Printing to PNG reverses Hebrew letters, exchanging the labels for wages and purchases. |
| High | [One deposit counted twice](extra-deposit.md) | With one iteration per calculation, entering 125 saves 125 in the terminal and 250 via set. The recommended get then reports 500. |
| High | [Two sums for the same costs](selection-cost.md) | With Calculate showing, the terminal counts a saved 400 but skips the same stale figure after editing. The selection gives 470 or 70 until F9 gives 570. |
| High | [C example quotes zero](zero-quote.md) | A blank term or a score passed as text prints a monthly payment of 0.00. The C call succeeds and the saved file holds #NUM! or #VALUE!. |
| High | [Loan payment lost on handoff](loan-handoff.md) | CLI recalc saves #NAME? for both C sample results. With a fallback it cuts the monthly quote by 376.41. Both copies pass diff. |
| High | [Saved schedule missing 240 dates](schedule-save.md) | Saving immediately after Enter leaves all due dates, XNPV and XIRR blank on disk. The App shows the new last date before Saved. Recalc restores the values. |
| High | [Two loans in one explanation](deposit-steps.md) | After a larger deposit, C, Python, Node and C# explain the principal as 200,000 but still use 250,000 at the new rate. The final step gives 2,666.07 for a payment of 2,132.86. |
| High | [Old payment after a rate change](manual-payment.md) | A manual workbook returns 2,289.67 until calculation gives 2,666.07. The benchmark’s model route accepts the stale payment while lib stops. |
| High | [Retyping 200 removes 400](retype-total.md) | The terminal and CLI let a typed amount block a sorted list. A live App also accepts 120 over a new result and cuts the bill from 645 to zero. |
| High | [Terminal hides a refused total](terminal-refusal.md) | The grid and App table leave amounts blank. One saved bill keeps 300 for three units at 150. Clipboard text turns an unavailable price into a fee-only bill of 10. |
| High | [Old discount still in the file](old-discount.md) | Replacing or clearing the only discount note removes it from the CLI listing. Both saved copies still contain the note. |
| High | [Loss becomes a gain](red-loss.md) | Copying a red loss and an equal gain through the terminal clipboard changes the total from 0 to 800. Internal paste keeps both signs. |
| High | [Filtered sales on the clipboard](filtered-copy.md) | After Visible Cells Only, internal paste totals 215 but the last text sent to the terminal still includes another branch’s 200. |
| High | [Product codes collapse on transfer](code-transfer.md) | Value2 turns 0012 and 12 into the same number in Python, JavaScript and C#. A lookup gives 85 instead of 260. A terminal paste keeps 007 on paper but charges 300 instead of 750. |
| High | [Two parcels get the same label](parcel-label.md) | Python and C# turn distinct 16-digit numbers into one text label. The second parcel is billed at 85 instead of 375. Node and all three lookups by number give 375. |
| High | [Shipment IDs merge in C#](shipment-id.md) | An int parameter receives 2147483647 for four distinct IDs. The last shipment picks up a charge of 85 instead of 375. A long worked. |
| High | [Long IDs merge](lookup-id.md) | The Python function and saved workbook return the wrong row’s 125 instead of 375. Text IDs work. |
| High | [Last label zeroes sales](product-label.md) | Filling one missing product label changes all three amounts to text in a Python function. The report saves 0 instead of 445. |
| High | [NumPy date import](numpy-dates.md) | Nanoseconds become days. Three short bookings each reach the daily maximum and print at 1,800 instead of 900. |
| High | [A one-hour job pays −150](offset-pay.md) | Python discards UTC offsets and saves negative pay. Normalizing the same start to UTC first gives 150, as does Node under UTC. All ten formulas pass diff. |
| High | [Two shifts merge](skipped-hour.md) | A Node script copying UTC times through toDate saves 02:30 twice and cuts fees from 150 to 75. Keeping the serials gives 150 in both time zones. |
| High | [Today marked as future](midnight.md) | After local midnight the Linux CLI saves different dates from VBA Now and worksheet TODAY in the same run. |
| High | [Replaying a clock drops a payment](replay-clock.md) | Reusing the 1904 engine’s NOW result as its fixed clock moves the date back 1,462 days. Python and Node both save zero instead of 1,200. |
| High | [Conflicting report dates](macro-date.md) | With 24 December fixed, Python VBA recorded the local test date and Node VBA recorded 1 March. The sheet showed 24 December in both. |
| High | [Dates shift by four years](date-1904.md) | Python, JavaScript and C# write the wrong day to 1904 workbooks. |
| High | [Early renewal](renewal-date.md) | A Python or C# function receives 23 December 2022 from a cell displaying 24 December 2026 and saves the wrong decision. |
| High | [First full calculation](first-calculation.md) | The two interfaces disagree on the first seeded draw and the number of calculation events. |
| High | [Wrong source for a draw](source-cell.md) | Python, JavaScript and C# pair 100 with the cell holding 200. Asking for the source runs the formula again. |
| High | [One invoice picked 20 times](invoice-draw.md) | Even with a full calculation between picks, Evaluate gives only 404 with seed 7. Three other routes each give 20 distinct invoices. |
| High | [Unseeded random draws repeat](random-replay.md) | Fresh workbooks repeat the sample without a seed. Direct calls with seed zero give different invoice lists in C, Python, Node and C#. Seeds 1 and 7 replay all twelve picks. |
| High | [Locale advice changes an amount](locale-formula.md) | A comma in a formula still separates arguments under de-DE. |
| High | [CLI changes calculation mode](cli-calculation-mode.md) | Even a recalculation saves manual workbooks as automatic. |
| High | [Stale SORT results pass diff](spill-diff.md) | A reported 100% match hides a saved 1,000 that recalculates to 240. |
| High | [Sunday pay cut in half](sunday-pay.md) | The recommended comparison lists all four shift lengths but omits every payment. Six hours drops from 1,500 to 750. Both files pass diff. |
| High | [Balloon payment change missed](balloon-review.md) | The recommended file comparison shows no change. Choosing Low monthly raises the final payment from 55,172.80 to 103,962.64. |
| High | [Costs appear on the price list](printed-margin.md) | The recommended comparison misses two columns becoming visible. The PDF now gives away a cost of 250 and a margin of 500. Switching a branch filter can also change both printed prices with no change in the subtotal. |
| High | [Pay North leads to South](payment-link.md) | The recommended comparison misses a changed link destination. Following it credits South with 750 while the total owed stays the same. Changing the label shows up. |
| High | [Order limit change missed](order-review.md) | The recommended comparison misses Red’s limit switching to Blue’s stock. The same order goes from a Stop alert to a printed bill of 1,650 with −4 Red left. |
| High | [Due date change missed](credit-dates.md) | The recommended comparison shows no change when a 2026 deadline becomes 2030. The amount due before 2027 drops from 1,200 to zero. |
| High | [Amount omitted from review](amount-omitted.md) | Two saved bills list the same label and formula. The recommended comparison misses the change from 100 to 125 beside the label. |
| High | [Three text changes disappear](text-changes.md) | The recommended file comparison exits 0 after delimiter and code changes. |
| High | [Starting payment ignored](setup-payment.md) | Both model-drive routes report a match despite reading different payments in setup. Including the payment in the snapshot catches the 293.49 difference. |
| High | [A refused read exits successfully](get-success.md) | A script can continue with no cell value. |
| Wrong data | [Paying the quote leaves a debt](short-cent.md) | Python, C# and C quote 300.12 on an instalment the sheet shows as 300.13. Node and the library’s ROUND keep it paid. |
| Wrong data | [First quantity billed three times](repeated-charge.md) | Value2 repeats the first row’s formula reference and totals 225. Formula and Formula2 reach all three quantities and total 825. Excel behaviour unverified. |
| Wrong data | [Price for a missing code](lookup-mode.md) | A blank last HLOOKUP argument gives #N/A in C and the worksheet. Direct Python and JavaScript calls save the preceding product’s price of 1,000. |
| Wrong data | [Draft becomes a charge](single-transfer.md) | Transferring a one-cell range adds 500 to the bill. Copying two cells together or wrapping the single result keeps the original total of 75. |
| Wrong data | [Sales rows regrouped](range-shape.md) | Python, JavaScript and C# accept the wrong dimensions and pair quantities with other quantities. |
| Wrong data | [Price change saved as zero](function-name.md) | Python and JavaScript accept a custom DELTA but the formula uses the built-in equality test. PRICE_DELTA gives the intended 15. |
| Wrong data | [Two quarters total zero](quarter-inputs.md) | The Python and JavaScript examples accept Q1 and Q2 as named arguments but read empty cells. Both sales_Q1 and explicit cell assignment give the correct 500. |
| Wrong data | [One fee for three deliveries](vba-column.md) | VBA counts a flat array as one row. The shared column rule gives the intended 75 in Python and only 25 in VBA. |
| Wrong data | [Skipped response counted](response-count.md) | Direct COUNTA reports 3 of 3, while the saved column holds two responses. Explicit null or None worked. |
| Wrong data | [Early dates move one day](early-dates.md) | January and February 1900 dates disagree with DATE. |
| Dead end | [A bill cannot be paid in full](full-payment.md) | The guide’s tax formula leaves Stop refusing 115 on a bill for 115. The largest payment in cents leaves dispatch on WAIT. Of 1,000 bills, 499 refused the exact amount. |
| Dead end | [Closing January blocks February’s payment](closed-month.md) | Python, Node and C# say the workbook is closed. February is still open. Getting B2 again through February brings the amount due from 600 to 400. |
| Dead end | [Missing price function](uncertain-price.md) | The guide’s built-in DNACALC.UNCERTAIN gives #NAME? for both price and cost in the Linux and library releases. |
| Dead end | [Quick build requires a Windows DLL](quick-windows.md) | The advertised Linux check fails after its examples pass. |
| Dead end | [No server after the page build](view-server.md) | The view guide points to an executable the build never produced. |
| Dead end | [Binary edits in a terminal](terminal-binary.md) | The Omarchy terminal opens and edits XLSB, then refuses Ctrl+S. The same program saves the same edit through set. |
| Dead end | [Workbook missing from VBA census](census-spaces.md) | One space in a filename turns two procedures into zero in the portability tables. Both commands exit 0. |
| Dead end | [Missing price changes](skip-prices.md) | Terminal Paste Special lacks Skip Blanks and arithmetic. Values clears the old coffee price. Python kept it and applied the zero price next to it. |
| Dead end | [No bulk order correction](replace-orders.md) | The catalogue lists Replace. Ctrl+H and the terminal palette cannot change just two orders from 3 to 5. Naming both cells with set prints the right 825. |
| Dead end | [Missing fees cannot be selected](blank-fees.md) | Go To Special is in the catalogue but absent from the terminal palette. Python picked out both missing charges and preserved the waiver, giving 175. |
| Dead end | [Cannot tick Paid boxes](tick-paid.md) | The terminal inserts checkboxes but cannot find the advertised command to tick the selection. Typing TRUE for each order clears the 415 due. |
| Dead end | [Last order out of reach](last-order.md) | Page Down stops before order 200 and its hold on 40 units. The heading takes one of the terminal App’s 200 rows. Splitting the table shows the hold. |
| Dead end | [Loan schedule missing](named-schedule.md) | All five bindings pass. A named range gives Source missing in the terminal App, while its address shows all 12 rows. |
| Dead end | [No anchor for a regional rate](local-binding.md) | The CLI lists and calculates South!TaxRate but refuses to bind it, even after asking for the sheet name. |
| Dead end | [Missing Explorer references](explorer-sources.md) | The final source check asks for two declarations that no longer exist. Verified without the browser. |
| Dead end | [Missing Notes stops a loan batch](loan-notes.md) | The guide’s C# handler catches a missing sheet through the workbook. Range throws COMException on Linux, leaving two of three quotes unsaved. |
| Dead end | [The first .NET project](dotnet-first-project.md) | Package installation stops in a fresh folder. |
| Dead end | [Approved insurance fee rejected](insurance-fee.md) | A nullable C# fee works when omitted. Supplying 0, 75 or 125 gives #VALUE! even after reopening. Checking for a blank before using double works. |
| Dead end | [Excel-DNA names missing](dotnet-aliases.md) | ExcelError, ExcelEmpty and ExcelMissing fail to compile until the project references DnaCalc directly. |
| Dead end | [Receipt cannot print with its calculation](receipt-print.md) | The C++ example reads the formula and both cells pass diff. PDF and PNG still ask for calculation after recalc. FORMULATEXT printed with the same add-in loaded. |
| Dead end | [VBA invoice cannot print](print-vba.md) | Guarded get and diff confirm 1,500. Print asks for a calculation even after recalc. An explicit VBA add-in stops print even if no cell uses it. |
| Dead end | [Office ZIP rejected](office-zip.md) | CLI users need the unpacked manifest. |
| Dead end | [Local Office files rejected](local-manifest.md) | In an unpacked manifest the CLI refuses the guide’s localhost URLs. Relative filenames load the same files and give 115. |
| Dead end | [Cannot compare loan offers](offer-inputs.md) | Python and Node reject a row of rates or two terms at addresses the reader never supplied. Naming the ranges gives all six quotes. |
| Dead end | [One rate stops the mortgage examples](one-rate.md) | With only 10% left, Python, Node and C# cannot print the 2,412.55 using the examples’ array handling. COUNTIF gives an error. C keeps the single payment in a table. |
| Dead end | [Loan benchmark example](drive-example.md) | The only JSON example is missing its required name. |
| Dead end | [NumPy payment count fails](numpy-count.md) | A column totals 475 but its first item fails in SUM and in a cell. A NumPy count saves #VALUE! while converting to int gives 2. |
| Dead end | [Python named arguments](python-keywords.md) | The runtime rejects calls accepted by the supplied signatures. |
| Dead end | [Sales list gives no total](branch-list.md) | AGGREGATE finds the largest sale but gives #VALUE! for the sum in Python, Node, C# and VBA. The worksheet gives 360. |
| Dead end | [Payment steps unavailable](loan-steps.md) | Python, Node and C# explain the C sample’s interest but refuse the monthly payment. Moving RATE_FOR into its own cell makes the instalment steps available. |
| Dead end | [No explanation for a milk bill](milk-steps.md) | XLOOKUP prices six units at 131.94. Python and Node refuse the steps if another product has an unsupported price. A division error there keeps the steps available. |
| Dead end | [No explanation for selected sales](selected-sales.md) | A total of 300 is available but the guide’s steps call says it has no value when SUM takes a reference to two separate cells. |
| Dead end | [Unused payment fallback](unused-payment.md) | Python and JavaScript print 2,666.07 and then throw when formatting the unused cell in IFERROR. A literal fallback works. |
| Dead end | [VBA loses access to the fee](vba-fee.md) | DnaGet raises error 5 for the whole row when a price cannot be calculated. Reading the adjacent fee alone gives 10. A division error keeps the row readable. |
| Dead end | [Price row fails to copy](price-row.md) | The JavaScript return type omits Unsupported. A successful read can fail on transfer with “[object Object]” or a Python TypeError. |
| Dead end | [Reading a spilled list](spill-address.md) | SUM accepts D1# and the object model reads the list, but the C and Python cell readers refuse that address. |
| Dead end | [Sheet address stops the shell](shell-address.md) | In interactive Bash and Zsh the printed get and skin bind commands fail with “event not found”. Single quotes worked. |
| Dead end | [C sample in a spaced folder](c-folder.md) | Bash splits the header and library paths. The same unpacked loan example worked with relative paths. |
| Dead end | [Which loan.c to compile](site-loan-source.md) | The website asks for a missing file. The archive’s namesake needs a different library. |
| Dead end | [soft_x87 C sample](soft-c-path.md) | The compiler looks in a directory the archive never creates. |
| Dead end | [Windows add-in guidance](windows-addin-guidance.md) | Readers without source can miss the option to try an Excel-DNA file. |
| Confusion | [South missing from a price review](branch-review.md) | The terminal finds both revised charges. Python, Node and C# miss South’s 1,000 when the formula goes through another sheet. All four get the right total. |
| Confusion | [Only one depot’s charges selected](crate-review.md) | Select Direct Dependents on eight crates gives 200, 500 or 100 depending on the active cell. Python finds all six charges worth 800. |
| Confusion | [Three changes at 15 digits](last-digit.md) | The guide says adjacent Intel and AMD results look alike at this precision. Two logarithms and a tangent change the last printed digit. Three export checks fail. |
| Confusion | [Loan payments fall short](last-instalment.md) | The four samples show 2,666.07 for 240 months and a total 0.98 higher than those figures give. Paying the displayed amount each month leaves 3.77 due. |
| Confusion | [Reversal missing from the steps](reversal-steps.md) | Repeating SUMIF with the three arguments shown by C, Python, Node or C# leaves zero due after a bank returns 300. The sheet and the full ranges keep 300 due. |
| Confusion | [Approval called “not needed”](payment-count.md) | With approval off, all four explain examples dismiss the IF that makes TAKE include every payment. The printed total rises from 325 to 655. An explicit zero keeps it at zero. Excel result unverified. |
| Confusion | [Where the VBA workbook went](vba-output.md) | Even with Windows compatibility, the example writes a file named `C:\Temp\made.xlsx` in the launch directory. Using made.xlsx produces the same contents. |
| Confusion | [VBA examples left out](vba-check.md) | The shared page promises checks for every example. The VBA guide and build task exclude both VBA examples. |
| Confusion | [Bread highlighted on a milk order](milk-choice.md) | The sheet accepts `milk` and `MILK` at 2,199. Confirming the highlighted item in the App switches to Bread at 1,850. With `Milk` the order stays put. |
| Confusion | [Two rates for one loan](rate-steps.md) | Python, Node and C# end the rate calculation at 9.25%. With precision as displayed, the payment uses 9% or 9.3%. The steps omit the rounding. |
| Confusion | [Sales listed despite a zero bill](blocked-sales.md) | Python and Node show 65, 150 and 200 in the final SORT step even when invisible empty text blocks all three. Clearing it restores the bill of 415. |
| Confusion | [Estimate opens instead of Approved](opening-price.md) | Switch tabs and save a new price of 160. Reopening in the terminal, Python or Node still shows the original estimate of 100 first. |
| Confusion | [415 in sales beside a total of 215](branch-total.md) | The App lists a filtered-out branch without marking it. The worksheet subtotal still excludes its 200. |
| Confusion | [Three matches from no readings](empty-check.md) | A single address given as a string instead of a list silently disables the whole snapshot in model-drive. |
| Confusion | [Which fee was used](fee-part.md) | The trace shows a special fee of 20. Asking for that step by text returns the standard 85. The total is correct. |
| Confusion | [Pivot support understated](pivot-recalculation.md) | The sample README says the engine relies on saved answers. The CLI matched all 254 results and detected both deliberately changed totals. |
| Confusion | [VBA in the listing](macro-listing.md) | The agent instructions say the CLI won’t show macro code. Both text and JSON list entire procedures. |
| Confusion | [Zero refusals in diff](missing-refusal.md) | A missing cached value hides a refused formula in the count the agent is told to report. |
| Confusion | [Three score checks for one quote](score-checks.md) | Reading problems twice runs RATE_FOR twice before creating a workbook. The example loan calls it again. The payment is correct. |
| Confusion | [Functions run during writes](early-calls.md) | Four scores reach RATE_FOR before the first read despite the guide’s promise. |
| Confusion | [French schedule](accented-dates.md) | Entering three accented month labels prints 46077, 46258 and 46380. The dates themselves remain correct. |
| Confusion | [Web view names](web-views.md) | First Steps and the current introduction describe different views. |
| Confusion | [Server JSON option](serve-json.md) | Following the blanket flag advice stops local startup. |
| Confusion | [Macro engine default](macro-engine-help.md) | The Linux CLI advertises VM3 but runs the example under JIT unless VM3 is selected explicitly. |
| Confusion | [Missing sample programs](sample-locations.md) | The link misses C# and offers only one PowerShell sample. |
| Confusion | [Missing soft_x87 examples](soft-examples.md) | The Linux archive links to five programs and processor evidence found only in the source tree. |
| Confusion | [Missing intermediate payments](drive-answers.md) | The comparison finds a differing repetition but cannot show the payment. |
| Confusion | [Formula-only names](formula-only.md) | Eight available names cannot be imported as JavaScript functions. |
| Confusion | [Indexed price list refused](array-like.md) | The npm declarations include ArrayLike, but SUM and set reject a plain indexed object. Array.from worked. |
| Confusion | [Loan validation transcript](loan-validation.md) | The distributed workbook passes the illustrated failure. |
| Confusion | [Workbook library sizes](library-sizes.md) | Native and WebAssembly files each exceed the guide by about 20 MB. |
| Confusion | [Successful loan flagged](loan-check.md) | A Python check of engine.failure is true on the first successful quote. It returns a function before any exception. |
| Confusion | [Python division errors](python-division.md) | A zero denominator produces #DIV/0! despite the blanket #VALUE! rule. |
| Confusion | [Linux runtime for soft_x87](soft-linux-runtime.md) | The shared library requires GLIBC_2.34 symbols in all three Linux x64 packages checked. |
| Confusion | [Rust README example](rust-readme.md) | A rustdoc marker in the soft_x87 archive stops compilation when copied as printed. |

## Worked here

- All 21 cached release files matched their published checksums. The guide payments agreed in C, Python, Node and C# once the .NET project existed. All five soft_x87 examples and 47 Rust tests passed with the setup in [STATE.md](STATE.md).
- Python and Node matched 158 Excel targets across 93 workbooks. Four languages agreed on 1,200 loan offers and 500 receipts with prices rounded to cents. With regional settings on the functions themselves, Python and Node read all 693 loan principals correctly.
- All eleven Consolidate functions matched 7,128 independent calculations with ordinary labels, credits and reordered months. All 72 printed summaries matched across four regions.
- Clearing the output on a separate sheet and specifying headings gave 720 correct Advanced Filter extracts. Copying visible areas separately as values kept all 8,040 receipt rows across 204 exports.
- Date fills starting at midnight matched 14,976 calendar values in four regions with the engine and workbook calendars aligned. Whole basis points kept the last rate in all 700 series.
- Selecting A1:B4 before running the C++ price example kept all three selling prices in the chart. The C, C# and Office examples worked together. The packed C# add-in kept the 900 and 300 freight split when moved under its original filename. WriteReport produced 7.48 for two items including tax. The saved cells, recalculation and PDF agreed.
