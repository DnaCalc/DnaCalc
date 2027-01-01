# Independent review · 2027-01-01 22:32 UTC

**One of 25 faults confirmed since resuming still reproduces on clean master `b75e48f14`.** In Manual, [Calculate Sheet, Calculate Now, Calculate Sheet](calculate-other-sheet.md) can leave a formula on the other sheet showing 40 instead of 52. All three commands succeeded. Paste Values saved 40 even after the formula caught up. Wait for Calculate Now to finish before calculating a sheet or copying the result.

**The workbook request can disappear between two sheet calculations.** [TLA+](cases/SheetRequests.tla) found the shortest sequence. The native page worker matched all 40 short trials and [Lean's predictions](cases/RequestBalance.lean#L55-L86) in 132 longer ones. All 44 arrivals in that gap saved 40. These checks used worksheet commands on Linux. [Physical keys and Excel timing](excel-questions/calculate-both-copies.md) remain untested.

**All four latest repairs held.** [Two open copies](calculate-both-copies.md) now combine repeated Calculate Now requests equally. [Linked tables](linked-trial.md) gave the current result on the first calculation in all 120 edit sequences. [Saved chart labels](saved-chart-code.md) followed the worksheet. [Remove Duplicates](duplicate-bird-counts.md) refused partial records without erasing anything.

Master's [register](../findings.tsv) lists 174 reviewer reports, excluding the new case: 171 repaired, two no-fault and one awaiting Excel. [Commit queue](STATE.md#review-queue): 1,406 reviewed, 509 pending.
