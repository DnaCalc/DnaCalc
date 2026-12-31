In the generated [events-s.xlsm](cases/events-s.xlsm), how many SheetCalculate events does Excel record in Notes!A3 on setting Lines!A5 to 1 immediately after opening and calling Application.CalculateFull once?
Use automatic calculation with events on and no intervening reads. The Python workbook and application calls give 6 and 4, respectively.

In one Excel application open Jan/Sales.xlsx and Feb/Sales.xlsx in that order, as in [monthly-files.md](monthly-files.md). Does Excel refuse the second file, prompt, or keep both open?
If both stay open with February active, which folder does Workbooks(ActiveWorkbook.Name).FullName identify? Python and JavaScript pick January.

In a blank Excel workbook put text codes `0012` and `12` in A1:A2 and prices 85 and 260 in B1:B2. With D1:E2 formatted General, run `Range("D1:E2").Value2 = Range("A1:B2").Value2`.
Does Excel retain the two text codes or convert both to numeric 12? In [code-transfer.md](code-transfer.md), XLOOKUP(D2,D1:D2,E1:E2) then gives 85 instead of 260.

In Excel enter 100, 200 and 300 in B1:B3 and 75 in X1. Put `=LET(x,B1,y,B3,SUM(x:y))` in D1 and `=LET(x,B1,y,B3,SUM((x):(y)))` in D2.
Does D1 sum the two columns or the three sales, and does D2 agree? In [weekly-preview.md](weekly-preview.md) the standalone formula gives 75 and the workbook gives 600 for D1.

Open [estimate.xlsx](cases/pricetabs/estimate.xlsx) in Excel, activate Approved, change its B2 to 160, save and reopen. Repeat in a fresh instance using Worksheet.Activate and Save from automation.
Which tab opens in each case? The Linux terminal, Python and Node all reopen Estimate with 100 while Approved holds 160.

Open [budget.xlsx](cases/revisions/budget.xlsx) in Excel, select C2:C4, press Alt+; and Ctrl+C, then select B2 alone and press Ctrl+V. Does Excel warn before replacing any hidden value?
Does the 60 land in hidden B3 or visible B4? The Linux terminal puts it in B3 without a warning.

In Excel put 1, 4 and 6 in A2:A4. Set `Range("B2:B4").Value2 = "=$A2*75"`. Repeat with Formula in C and Formula2 in D.
Which references are in row 4? In [the library test](repeated-charge.md) Value2 keeps A2 and totals 225, while both formula properties reach A4 and total 825.

Open [north.xlsx](cases/filtered-sales/north.xlsx) in Excel with Table1 filtered to North. In B5 immediately below the table press Alt+=, then Enter. Repeat on [south.xlsx](cases/filtered-sales/south.xlsx).
What formula and total does Excel give for each filter? The [Linux terminal](filtered-autosum.md) proposes SUM(B2:B4) and gives 415 for both.

In Excel start with Branch, Units, Price and Sales in A1:D1, then three rows with units 2, 5, 1 and prices 75, 40, 65. Fill D2:D4 from `=B2*C2` before converting A1:D4 to a table with headers via ListObjects.Add.
After ListRows.Add and entering one unit at 100, does D5 calculate 100? DNA Calc leaves D5 empty and SUM at 415. Entering `=[@Units]*[@Price]` in the empty column after making the table instead gives 515.

In Excel set B2:B3 to 150 and 75, leave C2:C3 blank, put text month headings in B1:C1, `=SUM(B2:C3)` in B4 and `=SUM(B1:C3)` in B5. Cut B2:B3 and paste at C2. Repeat from scratch moving one row at a time.
Does the first move shrink B4 to `=SUM(B2:B3)` and zero while the two separate moves keep 225? In the Linux terminal B5 remains 225 either way. Cutting the pair back gives #REF! in B4, while Undo restores 225.

Open [arrivals.xlsx](cases/arrivals/arrivals.xlsx) in Excel with Finnish regional settings. At B2 press F2 then Enter without typing, save and reopen. Repeat in Japanese on a fresh copy.
Does COUNT in B6 stay at 4 and the bonus at 75? The [Linux terminal](arrival-times.md) saves B2 as text, B6 as 3 and the bonus as 50 in Finnish.

In Excel with en-US settings open [contract.xlsx](cases/hours24/contract.xlsx), press F2 then Enter on A2 without changing the 40-hour duration, calculate and save. What does the editor show and which number format is saved?
Does XLOOKUP in B2 still give 800 with C2 TRUE? The [Linux terminal](weekly-fee.md) changes the last bit of A2 and gives zero with C2 TRUE.

Enter 18:30 and 26:30 in A1 and B1, then 8:00 and 160 in D1 and E1. In Excel what do `=B1-A1=D1` and `=XLOOKUP(B1-A1,D1:D1,E1:E1,0)` give with no editing or rounding?
DNA Calc gives TRUE and zero instead of the fee of 160. Does Excel also need explicit rounding to whole minutes for this overnight shift?

In Excel enter 15 in A4 first, then `=NA()`, `=FILTER({1;2},{0;0})` and `=SEQUENCE(2)` in A1:A3. Put 80, 120, 200 and 50 in B1:B4.
Do COUNTIF and SUMIF on A1:A4 with criteria "#N/A", "#CALC!" and "#SPILL!" count all three errors separately? DNA Calc counts 1, 0 and 0 and sums 80, 0 and 0 from B1:B4 even though ISERROR is TRUE for each.

Under Swedish regional settings in Excel enter `=DOLLAR(150,2)` in A1, `=VALUE(A1)` in B1 and type the displayed text into a General cell C1. Repeat with the currency symbol first.
Does `150,00 kr` become 150 both ways? DNA Calc gives #VALUE! and text, while typing `kr 150,00` gives 150. See [the receipt check](receipt-text.md).

In French Canadian Excel calculate `=DOLLAR(1050,2)`, type `150 $` and `$150` into two General cells and check COUNT. Repeat for French and Italian Switzerland with `CHF 150` and `150 CHF`.
Which forms are numeric and what currency appears? [DNA Calc](statement-euros.md) gives euros and a count of zero in each region.

In Excel put 150, 200 and 65 in A1:A3, Hold in B2 and `=SORT(A1:A3)` in B1. What do `=ISREF(B1#)` and `=IFERROR(ROWS(B1#),0)` give while B1 shows #SPILL!?
DNA Calc gives TRUE and 1 even though COUNT(B1#) gives zero. Does Excel also give TRUE and 1 for B1 set to `=A1`, then FALSE and 0 for a literal 150?

In UK Excel open [base.xlsx](cases/money30/base.xlsx). Read the displayed currency on B4:B6 and each cell's NumberFormat. Assign each cell's NumberFormat to itself, save and reopen under US settings.
Which symbols change? [DNA Calc](payment-pounds.md) opens all three in dollars and saves B4 and B5 in pounds when reassigned separately. B6 retains its quoted dollar sign.

Open [missing.xlsx](cases/hold31/missing.xlsx) and [blocked.xlsx](cases/hold31/blocked.xlsx) in Excel. Does B2 open as an error in each, with Hold in B4 and 1 in B5?
After F2 then Enter in B2 without editing, save and reopen. Does ISERROR(B2) stay TRUE? [DNA Calc](invoice-hold.md) leaves the same visible label but prints 25 due and zero errors.

In en-US Excel open [sales.xlsx](cases/rates31/sales.xlsx), filter by A2’s value, increase A2:A5 from two to three percentage decimals and reapply. How many sales remain visible?
On a fresh copy increase only A2 before selecting by its value. Does Excel keep both equal rates? [DNA Calc](rate-filter.md) leaves zero rows after Reapply and only A2 in the second test.

Open [column.xlsx](cases/point33/column.xlsx) in Excel. From D2, does Left reach B2, and does typing `=` in D2 followed by Left insert B2 or hidden C2?
Repeat with Up from B4 in [row.xlsx](cases/point33/row.xlsx). [The Linux terminal](point-price.md) navigates to B2 both times but inserts C2 or B3 in the formula.

In Excel open [prices.xlsx](cases/links33/prices.xlsx), copy current prices C2:C4, insert a column at B and try Paste Link on Bill!B2.
Is the copy cancelled, or does the link use C or D? [The terminal](linked-bill.md) accepts Paste Link and reads C, now the old prices. Linking before insertion keeps the current prices.

In Excel open [budget.xlsx](cases/revisions/budget.xlsx). On B4 use Visible Cells Only followed by Ctrl+D. Does it use hidden B3 or visible B2?
From a fresh copy press Shift+Down at B2, then Ctrl+D. Does B3 remain 200? [The Linux terminal](hidden-fill.md) takes 200 in the first test and overwrites it with 150 in the second.

In Excel copy A1:E5 of [stock.xlsx](cases/stock36/stock.xlsx) to A7 with Paste Transpose. Is the first whole-number maximum for B8:D8 taken from B9 or C8?
Try 10 in B8 and 16 in C8 independently. [The Linux terminal](stock-limit.md) saves C8 as the limit. The CLI accepts 10 Red with only 6 in stock and refuses 16 Blue with 20 in stock.

In Excel open [South.xlsx](cases/budgets38/South.xlsx), select B2:B4, use Visible Cells Only, then Go To Special → Constants. Does the selection grow from B3 to all 13 constants?
Does `Range("B2:B4").SpecialCells(12).SpecialCells(2).Address` give the same scope? [The Linux terminal and libraries](clear-branch.md) include hidden rows. [North.xlsx](cases/budgets38/North.xlsx) gives just B2.

In Excel open [split.xlsx](cases/tills40/split.xlsx). From D4 press Shift+Up, Alt+; and Alt+=. Does AutoSum enter both totals, refuse the split selection or draft a formula? If it drafts one, confirm with Ctrl+Enter.
Compare starting from D2 with Shift+Down. [The terminal](hidden-till.md) gives North 260 from hidden D3 when starting below, and 310 from North’s own receipts when starting above.

Open [north.xlsx](cases/notes42/north.xlsx) in Excel with the filter on North and notes set to At end of sheet. Print the sheet, then repeat with [hidden.xlsx](cases/notes42/hidden.xlsx), where row 3 is manually hidden.
Does either report append South’s closed note from B3? The Linux CLI includes it on a second page in both cases.

Print [body.xlsx](cases/titles43/body.xlsx) and [whole.xlsx](cases/titles43/whole.xlsx) in Excel. Both repeat row 1 and print notes at the end. Does the B1 note “Do not split packs” appear when the print area starts at row 2?
In two fresh runs the Linux CLI repeated both headings and printed B2’s “Pack in pairs” in both files. It included B1’s note only when the print area started at row 1.

Open [criteria.xlsx](cases/parcels43/criteria.xlsx) in Excel and recalculate. Do SUMIF and COUNTIF for A3 match both 16-digit parcel numbers even though A2:A3 contain text?
In two Linux runs the bare codes gave 460 and 2, while adding “Box-” gave 375 and 1. XLOOKUP and SUMPRODUCT gave 375 either way. This file uses only worksheet functions.

In en-US Excel open [pay.xlsx](cases/pay45/pay.xlsx) and enter 08:30:00.000 and 10:30:00.000 into B2 and B3. What number format does Excel choose, and what two lines appear when pasted into a plain text editor?
Repeat without .000. [The Linux terminal](lost-hours.md) sends 30:00.0 twice with the fractions and preserves the hours without them.

In German Excel open [de-DE.xlsx](cases/rates46/de-DE.xlsx), clear C4 and C7, then assign each cell the Text of its neighbour in column B through Value2. What types and rates are stored?
With [the Linux libraries](local-rate.md), 9,250% becomes numeric 92.5 and 9,25% stays text. Entering either through the workbook gives 0.0925.

In Japanese or Korean Excel open [invoices.xlsx](cases/due46/invoices.xlsx), select A2:A4 and press Ctrl+Shift+#. What text goes to a plain text editor?
Paste the three lines from that editor into B2. Does E5 remain zero? The [Linux terminal](overdue-dates.md) reads 4-3-27 as 27 March 2004 and shows 1,200 overdue.

In Finnish Excel open [night.xlsx](cases/night47/night.xlsx), copy B2:C2 to a plain text editor and paste the text back into B3. What times and pay are saved?
The [Linux terminal](night-pay.md) sends 22.45 and 06.15, then saves 22.45 and 6.15 days. Pay rises from 562.50 to 1,260. Internal paste keeps 562.50.

In Excel open [cell.xlsx](cases/desk47/cell.xlsx) and [named.xlsx](cases/desk47/named.xlsx). Insert sheet row 2, save and reopen each, then follow Pay South in A7. Which cell is selected?
In [the Linux library](payment-link.md) the address link stays at C3, now North. The named link selects South at C4.

In Excel open [fresh.xlsx](cases/desk47/fresh.xlsx), duplicate Jan and follow Post receipt on that new tab. Does it select the copy’s own B2 or the original Jan!B2?
The [Linux library](payment-link.md) gives the copy its own PaidHere name but the link still selects Jan!B2.

In Excel open [direct.xlsx](cases/paid49/direct.xlsx), recalculate in full and check D2:E7 and F8. Do all six comparisons give TRUE while XLOOKUP misses payments of 115, 230 and 57.50 and leaves 402.50 due?
In two Linux runs both ordinary multiplication and the guide’s FIRST.GROSS gave that split. Does [rounding B2:B7 to cents](cases/paid49/rounded.xlsx) also bring Excel’s balance to zero?

In Excel, if the name Cancelled in [visible.xlsx](cases/mark50/visible.xlsx) evaluates, apply strikethrough to B3 and press F9. Does C4 fall from 225 to 75 or does it take Ctrl+Alt+F9?
[The three Linux libraries](collection-amount.md) still give 225 after ordinary calculation. Both full calculation methods give 75.

Open [normal.xlsx](cases/branches52/normal.xlsx) in Excel with both sources closed and link updates off. Select B2, press F2 then Enter without changes, save and reopen.
Does B2 still point to South/Sales.xlsx with 250, and what path appears while editing? [The terminal](sales-link.md) changes the link to North and gives 150.

Open [the milk order](cases/tea52/py-milk-save.xlsx) in Excel without Sales.xlsx, decline link updates and replace Milk in B1 with Tea. What do B3 and B4 give?
Does Excel show an error or a warning for the missing linked price? [DNA Calc](tea-order.md) gives zero for both. The original price list has Tea at 65.

In Excel with British regional settings open [bank.xlsx](cases/freeze55/bank.xlsx), calculate, then run `Range("C2:C4").Value2 = Range("C2:C4").Value2`. Which cells become dates and what is E5?
Does Paste Special Values on the same range in a fresh copy keep E5 at 1,275? [The Linux libraries](march-receipts.md) give 325 after Value2 and Python keeps 1,275 with Paste Special.

In British Excel open [receipts.xlsx](cases/april56/receipts.xlsx), select A3, enter 30/03/2028, press Tab and reapply the filter. Which address is active after row 3 disappears?
Does typing 350 then Enter change hidden March receipt R15 or visible April receipt R16? [The Linux terminal](hidden-march.md) changes R15 without warning.

In German Excel open [de-DE.xlsx](cases/dec57/de-DE.xlsx), recalculate and compare D13:G13 for the cutoff “24 Dezember 2028”. Do COUNTIF and SUMIFS give 12 and 7,800 with the text criterion?
Do the labels in May, June, July and October work too? [DNA Calc](december-due.md) gives zero for all five months while DATEVALUE and the date numbers keep the correct totals.

In German Excel open [de-DE.xlsx](cases/voucher58/de-DE.xlsx), recalculate and compare COUNTIFS(C2:C5,B3) with COUNTIFS(B2:B5,C3) and COUNTIFS(B2:B5,VALUE(C3)). Does the direction change the match?
[DNA Calc](voucher-check.md) gives 1, 0 and 1 for the same €150 voucher and flags all €1,650 as unknown.

In Excel with table expansion enabled open [amount.xlsx](cases/order59/amount.xlsx), type 5 in A5 and press Enter. Is row 5 visible and does E7 show 825? Enter 2 in A6. Which rows are visible now?
Does filtering on [Units](cases/order59/units.xlsx) give the same result? [DNA Calc](newest-order.md) shows 450 then 825 with the Amount filter and 825 then 975 with Units.

In Excel with table expansion enabled open [grow-custom.xlsx](cases/limit59/grow-custom.xlsx) and enter 6 in A5. Does Stop fire before the table grows? If accepted, does entering 6 again trigger Stop?
Does [ready-custom.xlsx](cases/limit59/ready-custom.xlsx) give the same result? [DNA Calc](extra-unit.md) saves −1 left only when this entry adds the row, even with validation on A2:A12 throughout.

In Excel copy G14:G16 to A5 in fresh copies of [select Send](cases/batch60/in-4.xlsx), [exclude Hold](cases/batch60/out-4.xlsx) and [prepared rows](cases/batch60/qty-7.xlsx). Which orders are visible immediately after Paste?
[DNA Calc](newest-order.md) shows 450, 1,200 and 1,200 respectively. Does Reapply Filter give 750 in each file?

Open [orders.xlsx](cases/pay61/orders.xlsx) in Excel, recalculate and switch D1 from FALSE to TRUE and back. Does D5 give 655, 325 and 655 while D4, D6 and D7 give 0, 325 and 0?
In [the Linux example](payment-count.md), IF(D1,D2,) gives zero in D3 but passes an omitted row count inside TAKE. What does F9 on that IF show in D5?

In Excel, do `=RATE(240,1000,-240000)` and `=RATE(240,PMT(0,240,-250000),-250000)` give zero or #NUM! with no starting guess?
DNA Calc 0.3.1 gives #NUM! for both on Intel and AMD settings. Does adding `,0,0,0` before the last parenthesis give exactly zero for the first and about 1.31 × 10⁻¹⁰ for the second?

In the same Windows Excel build on Intel and AMD, open [intel.xlsx](cases/print65/intel.xlsx) and calculate in full. Which 15-digit values appear in C3:C6 and which reviews in E3:E6 say Check?
[DNA Calc](last-digit.md) shows LN(121.78) alike but changes the last displayed digit of LN(1062.99), LN(3598.73) and TAN(19.4131) between processor settings. Do the corresponding Excel values each differ by one ULP?

In Windows Excel open [review.xlsx](cases/quote65/review.xlsx), calculate fully and compare B2, Range.Formula and Range.Formula2. Is there an @ before A2:A5 when editing B2?
Does F2 then Enter without typing change B2 or the saved end period argument? [DNA Calc](payoff-hold.md) changes Hold to 3,044.77 and Review to Collect.

In Excel print the active sheet of [money2.xlsx](cases/pages65/money2.xlsx) and [short2.xlsx](cases/pages65/short2.xlsx) without scaling. After shortening the schedule to one month, do the number formats on B6:D245 leave extra pages?
DNA Calc prints identical first pages, then five completely blank pages for the long format range. Formatting B6:D6 alone gives just one page. Does Excel include any blank pages?

In en-US Excel calculate [batch2026.xlsx](cases/year66/batch2026.xlsx) fully in 2027. Do SUMIF and COUNTIF treat text codes 12-24 and 12-24-27 as the same account despite A2=A3 returning FALSE?
[DNA Calc](year-bills.md) gives 2,000 in C4 in 2027 and 1,000 in 2026 and 2028. What does Excel give in C4 and D4 in those years?

In Excel recalculate [milk.xlsx](cases/crate67/milk.xlsx), then set D3 to TRUE. What are the dimensions of H2# and the totals in B5:B8 before and after?
[DNA Calc](crate-deposit.md) returns two columns then one. B5 falls from 250 to 175 and B6 goes from 100 to 175. Does Excel also drop the deposit in the combined lookup?

In Excel recalculate [order.xlsx](cases/fallback67/order.xlsx), then change E2 from 25 to 50 and finally to `=NA()`. Do B6 and B7 give the same invoice at each step?
[DNA Calc](fallback-price.md) gives 275 throughout for the E2 fallback in SUMPRODUCT. With E2+0 it gives 525, 775 and #N/A. What do B6:B10 show in Excel?

In Excel open [order.xlsx](cases/stock69/order.xlsx), change C3 to 19 and A8 to Rice. For the whole-number Stop rule in B8, the lower bound is 2 and the upper bound Limit now equals 1. Can you enter 1 or 2?
DNA Calc accepts both and reports Validation.Value True even though E8 is FALSE. A custom rule checking both inequalities rejects both.

In Excel keep [Orders.xlsx](cases/bill69/daily/Orders.xlsx) open, open [Invoice.xlsx](cases/bill69/daily/Invoice.xlsx) alongside it, update the links and fully recalculate. Do B2 and B4 include both daily subtotals?
[DNA Calc](linked-subtotal.md) gives 810 instead of the source's 405. With the two north files beside each other it gives 405 instead of 175. Does Excel also include the filtered-out charges?

Open [spill.xlsx](cases/review70/spill.xlsx) in Excel, change B2 to 250 and calculate fully. Does B2’s Range.Dependents include F3, F4 and F7, and does F7’s Range.Precedents include B2?
Does Ctrl+Shift+] at B2 reach South’s 1,000 in F7? [DNA Calc](milk-review.md) selects only E2, F2 and F6. Repeat with [index.xlsx](cases/review70/index.xlsx), where the charges read E2# explicitly.

Open [sales.xlsx](cases/direct70/sales.xlsx) in Excel. Select B2:B4, press Ctrl+] and record the selection. Repeat with B3 active inside B2:B4, then with B4 active.
Does each selection include C2:D4 as Range.DirectDependents does in the Python library? The [Linux terminal](crate-review.md) selects just one pair of charges, worth 200, 500 or 100.

Open [linked.xlsx](cases/branch71/linked.xlsx) in Excel. On Rates change B2 to 250 and calculate fully. Do Ctrl+Shift+] and Range.Dependents from B2 both include D2?
From D4, do Ctrl+Shift+[ and Range.Precedents both include D3? The [DNA Calc terminal](branch-review.md) includes both cells via Orders. The libraries omit both.

In a copy of [offers.xlsx](cases/offer71/offers.xlsx) in Excel VBA, keep references to Approved and Draft. Rename them Previous and Approved respectively. What Name and Values does the first reference now return?
Delete through that first reference and reopen. Does Approved at 9.25% survive? [DNA Calc](approved-offer.md) leaves only Previous at 11.5%, even if the first reference was obtained by position.

In Excel open [pay.xlsx](cases/holds72/pay.xlsx), copy A1:D4 to A7 with Paste Special, Transpose and inspect the conditional formatting on B8:D8. Does Gold in C8 still show HOLD?
Is the first rule B8>B9 or B8>C8? [DNA Calc](payout-hold.md) uses B8>C8 and prints HOLD for Blue and Silver while Gold shows 350.

In Excel put `=PMT(28%/12,120,-75000,0,0)` in B4. Compare `=RATE(120,B4,-75000,0,0,1%)` with `=RATE(120,B4,-75000,0,0)`. What does each return?
In the released Python library the direct RATE call with the 1% starting guess gives #NUM! while the default recovers 28% divided by 12. Does Excel also stop with that guess?

In Excel VBA open [order.xlsx](cases/stock73/order.xlsx) and keep FormatConditions(1) for B2:B4 and C2:C4 separately. Delete the first rule. What AppliesTo and Formula1 does the second object now return?
Delete through that second object. Does the rule on D2:D4 survive? [DNA Calc](dispatch-rule.md) leaves Low on C and replaces WAIT with SHIP 10.

In Excel VBA open [bills.xlsx](cases/bills73/bills.xlsx). Keep the Bills ListColumn named Offer and its DataBodyRange. Delete Estimate. Does the column still return Offer and the same range as the one kept?
On another copy keep the Milk ListRow and its Range, then delete Tea. Do both still identify Milk? In [DNA Calc](approved-bills.md) only the two Range objects follow their original entries.

In Excel VBA open [jobs.xlsx](cases/wage74/jobs.xlsx). Keep the Name HoursWorked and its RefersToRange. Delete the LastWeek name and insert a row above row 1. What name and address does the retained object return?
Would setting its RefersToRange.Value2 to 8 change B3:B5 or C3:C5? [DNA Calc](shift-rates.md) replaces the hourly rates in C and pays 136 instead of 1,960.

In Excel open [queue.xlsx](cases/queue74/queue.xlsx) and delete row 2. Which formulas do the first two chart data labels use? Does the second bar still say WAIT for Gold?
[DNA Calc](dispatch-chart.md) keeps three label references. The first becomes #REF! and Gold takes Blue’s SHIP from D2. Does Excel also keep the labels at their old positions?

In Excel open [literal.xlsx](cases/bay75/literal.xlsx), change A3 to `="2"` and calculate. Make a fresh clustered column chart by calling SetSourceData on A1:B4 with xlColumns. How many series appear?
Does Pallets still use the text labels 3, 2, 1? [DNA Calc](bay-labels.md) creates a second series and assigns 30 pallets to Bay 3 instead of Bay 1.

In Excel filter [direct.xlsx](cases/debit75/direct.xlsx) to Due in Charges column C. With XValues on Branches, do the labels on the two remaining bars say East 430 and West 750?
[DNA Calc](paid-branch.md) pairs North with 430 and East with 750. Does Excel return three XValues and two Values as well?

In Excel put Jan to Apr in Loan!A2:A5 and 100, 200, 300, 400 in B2:B5. Define sheet names DueMonths and Payments for A2:A4 and B2:B4. Set Series.Formula to `=SERIES(Loan!$B$1,Loan!DueMonths,Loan!Payments,1)`.
Extend both names through row 5. Does Excel plot April? DNA Calc returns fixed addresses on assignment and still plots three points after SUM(Payments) rises from 600 to 1,000.

In Excel enter 24 Dec 2026 07:00 and 10:00 in B2 and B3 as in [hire.xlsx](cases/hire77/hire.xlsx). Save B3 in a new scenario and show it immediately. Does `=ROUNDUP((B3-B2)*24,0)` still give 3?
What serial is saved for B3 in the scenario? [DNA Calc](hire-hour.md) keeps 46380.4166666667 and bills four hours.

In Excel open [mix.xlsx](cases/color77/mix.xlsx). Filter by Selected Cell’s Font Color from A4 and on another copy from A2. Does either select both red refunds, totalling −215?
[DNA Calc](red-returns.md) saves a black filter from A4, which gets red from its number format, and a red filter from A2. Its subtotals are 510 and −150.

In Excel start with [loads.xlsx](cases/rush78/loads.xlsx). Cut A3:C3 to A7. In a fresh copy insert cells at A2:C2 shifting down. Does each edit succeed, and which column input does the Data Table retain?
[rush-loads.md](rush-loads.md) gives B3 for both, with 800 and 600 in E5. Using B7 after Cut or B4 after Insert gives 1,400.

In Excel open [bill.xlsx](cases/balance79/bill.xlsx) and enter 115 in D2. Does the decimal Stop rule with maximum C2 reject it while both D4 and F4 show TRUE?
Does a custom rule `=D2<=C2` accept it? [DNA Calc](full-payment.md) rejects only the decimal check with C2 set to `=B2*1.15` and B2 equal to 100.

In Excel open [orders.xlsx](cases/milk81/orders.xlsx), press F2 then Enter in C3 and type Milk and 4 in A5:B5. Does Orders extend to A5:C5 and bill 1,735, as it does with Escape?
Does the edit change the formula type of all three bills? [DNA Calc](unbilled-milk.md) stores three one-cell array formulas and leaves C5 empty.

In Excel open [dispatch.xlsx](cases/tea84/dispatch.xlsx), keep A3.Comment, sort A2:C4 by units descending and call Text on that object. Does it still read Tea’s payment hold, read Bread’s inspection hold or refuse?
[DNA Calc](bread-hold.md) keeps the object at A3 and replaces Bread’s instruction when recording Tea’s payment. Does a retained Hyperlink also switch from B9 to B10 in [register.xlsx](cases/tea84/register.xlsx)?

In Excel open [orders.xlsx](cases/sort84/orders.xlsx) and call Range("A2:C4").Sort with Range("B2") as the only argument in VBA and then C# Interop on a fresh copy. Which direction does each use?
[DNA Calc](sort-bill.md) puts names in Due and totals zero in C#. Python keeps 4,500 as does C# with xlSortColumns.

In Excel open [rule.xlsx](cases/tickets85/rule.xlsx), select A1:D5 and remove duplicates with headers, comparing Ticket alone. Does South-101 survive? Repeat with [direct.xlsx](cases/tickets85/direct.xlsx).
On fresh copies filter by the value at A3. [DNA Calc](south-ticket.md) drops South only with the rule and saves North-101 when filtering from South-101 there.

In Excel open [invoice.xlsx](cases/invoices85/invoice.xlsx), select A6 alone and sort largest first with headings. Does the sort include the subtotal in A10?
Clear the filter and select South in column C. [DNA Calc](branch-invoice.md) moves Milk beyond the filter, prints it for South and asks both branches for 600.

In Excel open [blank.xlsx](cases/paid85/blank.xlsx), select B5:C5, press Alt+= once and then enter 2250 in C3. What are the two total formulas and the final balance?
Repeat with [zero.xlsx](cases/paid85/zero.xlsx). [DNA Calc](paid-again.md) starts the payment sum at C4 with a gap and C2 with a zero, leaving 3,000 or zero due.

In Excel select F2:F3 in [running.xlsx](cases/paid85/running.xlsx) and press Alt+=. Does the shortcut include the hidden subtotal and also its two inputs?
Repeat with [clear.xlsx](cases/paid85/clear.xlsx). [DNA Calc](paid-again.md) gives 12,000 with the subtotal and 3,000 without it. The three months total 7,500.

In en-US Excel open [bank.xlsx](cases/bank86/bank.xlsx) and split A2:A4 at the vertical bar into B2 with Text, DMY and General. Set DecimalSeparator to a point and ThousandsSeparator to a comma. Is C2 numeric and what is D8?
Repeat on a fresh copy without either separator argument. [DNA Calc](year-receipts.md) gives text and 950 due with them, a date number and zero due without.

In Excel open [text.xlsx](cases/jobs86/text.xlsx) and use Range("B3:B4").Replace "125", "150", xlPart, xlByRows, False. Do the two Text cells become formulas? Repeat with [quoted.xlsx](cases/jobs86/quoted.xlsx).
[DNA Calc](draft-charges.md) prints 1,275 due after the first change and 75 after the second. Both began at 75.

In Excel open [orders.xlsx](cases/round86/orders.xlsx), subtotal A1:C5 by Branch with SUM on Charge and summaries below, then remove subtotals on A1:C8. Is row 3 still hidden and what is C7?
Repeat Subtotal with replacement on [grouped.xlsx](cases/round86/grouped.xlsx). [DNA Calc](tomorrow-milk.md) shows Milk tomorrow and increases Due today from 1,050 to 1,500 on both routes.

In Excel subtotal A1:D5 of [Different.xlsx](cases/till87/Different.xlsx) at each change in Till with Sum on Net and With tax. Does A4 say West 07 Total or East 07 Total?
Repeat with [New.xlsx](cases/till87/New.xlsx). Does Excel make two groups? [The Linux libraries](west-till.md) label West as East and combine the two tills in the second file.

In Excel with [orders.xlsx](cases/copy87/orders.xlsx) call `Range("A9:C13").AdvancedFilter xlFilterCopy, Range("D4:D5"), Range("A1")`. Does the original list below the output survive?
Repeat from a fresh copy with South in D5. [The Linux libraries](extract-orders.md) erase A9:C13 in both cases.

In Excel with [orders.xlsx](cases/copy87/orders.xlsx) call `Range("A9:C13").AdvancedFilter xlFilterCopy, Range("D1:D2"), Range("F1")`. Repeat with D4:D5 instead of D1:D2.
Do G2:H3 still show West’s Tea and Milk beside East? [The Linux libraries](second-extract.md) leave 800 there. Specifying F1:H1 the second time gives 500.

In Excel open [tables.xlsx](cases/total88/tables.xlsx), copy North!C2:C3 to South!C2 and change North!A2 to 7. Does South!C2 now name NorthOrders, and does South!C5 change from 450 to 900?
Repeat on a fresh copy with `Worksheets.FillAcrossSheets Worksheets("North").Range("C2:C3"), xlFillWithContents`. [DNA Calc](north-units.md) also changes West on that route.

In Excel open [due.xlsx](cases/due88/due.xlsx), auto-fill A2 down through A5 and check the time in A3. Repeat with [time.xlsx](cases/due88/time.xlsx) and with xlFillDays on fresh copies.
Does A3 keep 18:00 in all four runs? [DNA Calc](noon-fees.md) keeps it only with default AutoFill when the time is visible. The other runs add 225 in late fees.

In Excel open [loan.xlsx](cases/stress88/loan.xlsx) and run `Range("A9:A18").DataSeries Rowcol:=xlColumns, Type:=xlLinear, Step:=0.0025, Stop:=0.115`. Does A18 hold 11.50% and does B22 say NO?
Repeat without Stop on a fresh copy. [DNA Calc](rate-stop.md) leaves A18 blank and says YES with Stop. Without it A18 fills and the answer is NO.

In Excel open [shift.xlsx](cases/wage89/shift.xlsx), assign `Range("B2:B4").Formula2 = Range("B2:B4").Formula2` and compare B3.Value2 and B8 before and after. Repeat with B3 alone.
Does either write change the finish or the pay? [DNA Calc](shift-pay.md) shows 08:00 to 16:00 throughout but pays 1,050 instead of 1,200 in both cases.
