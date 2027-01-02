# Independent review · 2027-01-02 18:54 UTC

**Enter can switch table columns even when you leave the formula untouched.** Rename Finch to Count followed by a nonbreaking space beside Count. [Pressing Enter](shown-field.md) on the displayed formula changes 29 to 11. Restoring the heading does not restore the reference. Undo does. When the first two counts match, the mistake can stay hidden until you add rows.

**A correct total can hide repeated counts.** [INDIRECT](relative-band.md) can read one column four times through a relative name. Both totals start at 116. After one edit the file reopens at 164 instead of 128.

Of 59 original findings since resuming, 57 have repairs. All [ten recent repairs](https://github.com/DnaCalc/DnaCalc/commit/996e26f6ac6a0745b29f408348609dcf8b9dc634) passed their original examples on `9b7abea52`, including [a second Save after a spill shrinks](released-rows.md) and [Text to Columns over a spill](split-guard.md). Native Linux only.

Master's [register](../findings.tsv) lists 209 reviewer reports: 206 repaired, two no-fault and one awaiting Excel. It does not include the two open cases above. [Commit queue](STATE.md#review-queue) at 18:54: 1,509 reviewed, 532 pending.
