# Does a blank in a validation list allow zero?

**Waiting for Excel · 2026-12-29**

In a new sheet with automatic calculation, put 11 in A1 and 33 in A3. Leave A2 empty. On B1 set Data Validation to List, source `=$A$1:$A$3`. Clear Ignore blank and enable the in-cell drop-down and Stop alert.

1. Open the drop-down. Is there a middle item? If so, pick it and record what B1 contains, including `ISBLANK(B1)` and `ISNUMBER(B1)`.
2. Type `0`, `=0`, `=7-7`, `77` and `11` into B1 in turn. Which entries get a Stop alert? Cancel a rejected edit.
3. In the VBA Immediate window run `Range("B1").Value2 = 0` and then `? Range("B1").Validation.Value`. This checks the rule separately from typing. Repeat with A2 set to a literal 0, then `=1-1`, then `=""`.

**Prediction:** a genuinely empty A2 supplies no numeric zero. Typing 0 should fail and the rule should return False, unlike the two numeric controls. What does Excel do? Please record the build and distinguish an empty item from a numeric zero.

On DNA Calc `0534775be` the host list gave **11, 0, 33** with an untouched or cleared A2. All three zero entries and 11 succeeded and passed the audit even on XLSX reopen. Only 77 was refused. `ISBLANK(A2)` returned TRUE and `IFERROR(MATCH(0,A1:A3,0),-1)` returned −1. A literal or calculated zero also allowed zero. With `=""` in A2 the middle item was empty text and all three zero entries were refused. The worksheet functions are controls, not evidence for Excel's validation rule. No defect counted.
