# Editing food in a second budget discards an open budget’s pay rise

**High · lost work.** Comparing two household plans can leave 2,400 out of the first plan’s monthly balance. Neither workbook needs to be closed. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [house13.xlsx](cases/house13.xlsx) in a fresh session. Choose App → Earnings. Enter Salary `26750` and Overtime `1500`, tabbing out of each field. Leave [both amounts pending](cases/wagein18w.png).
2. From the App, choose File → Open and open [costend13.xlsx](cases/costend13.xlsx) in the same session. Check Food in B5. In App → Bills, try `6400` for Food and press Tab. [Leave this pending too](cases/twobills18w.png).
3. Return to Grid. Use the View ribbon → Switch Windows → **1 house13.xlsx**. Choose App and check Earnings. On Bills, enter the original food estimate from the second workbook, `6200`. Tab out and click Apply inputs.
4. Check Left, switch to Grid and select B7. Save As and reopen [the downloaded budget](cases/bal18w.xlsx) in a fresh session.

**Observed.** [The earnings fields have reverted](cases/wageout18w.png) to 24,600 and 1,250 before Apply. There was no warning. Apply takes only the new food estimate. [Left is 6,850](cases/remain18w.png) and [stays there on reopening](cases/balopen18w.png).

**Expected.** Each open workbook should keep its own pending entries until the user applies or discards them. The Pages section in `docs/design/front-end/MINI_APPS.md` says Apply inputs covers the whole App. The first plan should have 26,750 + 1,500 − 12,800 − 6,200 = 9,250 left.

**Frequency and control.** 2/2 fresh starts through Save As, one checked again on reopening. In another fresh run I visited Bills in the second App but left Food alone. [The pending earnings survived](cases/peek18.png) and [the first plan saved 9,250](cases/take18p.xlsx). Reading just the second Grid also worked. This loss requires no Reset, unlike [the single-budget case](lost-earnings.md).

**When updating both plans.** In a separate fresh run I clicked Apply inputs on Earnings before opening the second workbook. I could then leave 6,400 pending there and apply 6,200 back in the first. [It reopened at 9,250](cases/priorok18.png).

## The same loss with two unsubmitted delivery forms

1. In a fresh session open [vr18.xlsx](cases/vr18.xlsx). In App → Dispatch enter [J05](cases/job18b.png), Due, E, `12/30/2026 11:30`, 6000, 2.194 and 6.45%. Tab to Submit and leave the row pending.
2. File → Open [fuelapp18.xlsx](cases/fuelapp18.xlsx). In its Dispatch form enter J12, Due, E, `12/31/2026 14:00`, 8210, 2.002 and 3.5%. Tab out and leave this one pending too.
3. From Grid use View → Switch Windows → 1 vr18.xlsx. Open App. Repeat for 2 fuelapp18.xlsx.

In 2/2 fresh runs [all seven J05 fields were empty](cases/jobr18b.png) and [J12 was still filled in](cases/joblast18b.png). Neither table had gained a row.
