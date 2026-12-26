# Answers to p2-01-calc-func-value

The review's report: [p2-01-calc-func-value.md](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md). The numbers count its findings from the top.

## 01-01 Unbounded Recursion in Regex Perl Extended Classes (`(?[...])`) Causes Stack Overflow Abort

Review: high, [line 22](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L22). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

The reader no longer goes down without end. We asked Excel how deep it goes (16.0.20729): round brackets inside `(?[...])` stand 13 deep, and one more is `#VALUE!`. The function now does the same. Chains of `!` (250) and of operators (1,000) are held to limits of this engine, and past them it gives DNA Calc's refusal, because Excel's answer is not measured.

Test: `deep_extended_classes_are_refused`.

## 01-02 Uncapped Output Allocation (Up to ~70 TB) and Unbounded Recursion in `REGEXREPLACE`

Review: high, [line 69](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L69). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

Both limits are Excel's own now (16.0.20729). `${n:-...}` and `${n:+...}` stand 10 deep, and one more is `#VALUE!`. The replaced text has at most 65,535 characters, and a longer one is `#CALC!`. The review's first formula asked for 70 TB and now ends at once.

Test: `replacements_are_held_to_a_depth_and_a_length`.

## 01-03 UTF-8 Char-Boundary Panic in `FILTERXML` Start-Tag Scanner on Untrusted XML

Review: high, [line 87](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L87). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The scanner takes only `'` and `"` as quotes, so `=FILTERXML("<a b=é>","//a")` is `#VALUE!`.

Test: `filterxml_takes_any_document_and_path`.

## 01-04 `FILTERXML` ~4,800× Memory Amplification, `O(N^2)` Marker Scan, and Unbounded Third-Party XML/XPath Nesting

Review: high, [line 108](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L108). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- The mark is now three characters: U+E000, one number and U+E001, chosen as one the text does not hold. A long run of private characters no longer makes it longer.
- Elements may stand 256 deep. A path may nest 64 brackets and chain 512 operators. The XPath library reads all of these by recursion, so past them the function refuses.

Test: `filterxml_takes_any_document_and_path`.

## 01-05 Unchecked `usize` Addition Overflow and Exponential Time DoS in Regex `width()` / `group_width()`

Review: high, [line 132](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L132). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Widths are added so that they stop at the largest number, and each group's width is worked out once. The review's pattern of 35 doubling groups now ends at once.

Test: `widths_of_doubling_groups_end_at_once`.

## 01-06 Integer Overflow in Regex Relative Group Reference (`Parser::group_number`) Panics in Debug and Miscompiles in Release

Review: high, [line 156](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L156). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The sum is checked before it is used, so a relative group past every number does not compile and gives `#VALUE!`.

Test: `a_relative_group_past_every_number_does_not_compile`.

## 01-07 32-Bit `usize` Multiplication Overflow in `GRID_LIMIT` Guards Causes Limit Bypass and Out-of-Bounds Panic on `wasm32`

Review: high, [line 188](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L188). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Both products are worked out in 64 bits before they are compared with the limit, so the browser refuses `=FILTER(A:XFD,A:A=A:A)` as the program does.

## 01-08 x87 Inline Assembly Restores Caller CW Without Clearing Newly Raised Sticky `FPSW` Flags, and `ext_tan` Can Underflow x87 Stack

Review: medium, [line 224](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L224). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Every routine clears the exceptions it raised (`fnclex`) before it gives the caller its control word back. `ext_tan` reads C2 and pops only what `fptan` pushed.

## 01-09 Hardware vs. Software `FPREM1` Quotient Divergence for `|x| >= 2^64` and Eager Evaluation Before `CIRCULAR_TRIG` Limit

Review: medium, [line 238](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L238). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The argument is checked first, so `=SIN(1E+308)` no longer runs the long reduction. With that check no caller reaches the range in which the two remainders can differ (2^64 and more), so the routines themselves are unchanged.

## 01-10 `ImageValue` Violates Rust's `Eq` and `Hash` Trait Contracts

Review: medium, [line 259](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L259). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Equality and the hash use one key for a size: 0 and -0 are one size, and so is every NaN.

## 01-11 `PartialEq for CalcValue` Omits `GroupCellReference` and `Unread` Metadata

Review: medium, [line 284](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L284). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Equality now also compares the reference of a group cell and the cell or work that is not read yet.

## 01-12 `GEOMEAN` Publishes `CalcValue::number(f64::INFINITY)`, Violating `calc-value/CONTRACT.md`

Review: medium, [line 301](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L301). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

The infinity is Excel's own: GEOMEAN of 1,061 quarters, a half and 38 ones is infinite in Excel (measured), and the function keeps that. The review is right that the contract said "infinities never". It now names this one case and says that a cell, and every argument that takes a number, refuses it.

Means of very large and very small numbers, such as 1,000 times 9.9E307, are ordinary numbers in Excel and here.

Test: `a_mean_of_the_largest_and_smallest_numbers_is_a_number`. How Excel saves the one infinite case is not known.

## 01-13 Regex Backtracking Verbs (`(*PRUNE)`, `(*SKIP)`, `(*COMMIT)`) Inside Positive Lookarounds Leak Out of the Assertion

Review: medium, [line 326](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L326). **Not a fault.**

PCRE2, which Excel uses, does this itself. In `pcre2_match.c` a positive assertion goes on only after "no match" or `(*THEN)`; the results of `(*PRUNE)`, `(*SKIP)` and `(*COMMIT)` leave the assertion and end the attempt around it. Only a negative assertion and a condition hold them, and this engine makes the same difference.

## 01-14 Panicking Internal Slice Contracts in `x87_chains.rs` and Missing `GENERATED_CELL_LIMIT` Check in `WRAPROWS`/`WRAPCOLS`

Review: low, [line 354](../2026-12-25-baseline-review/pass2/p2-01-calc-func-value.md#L354). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- `excel_exp_compensated` takes exactly two terms by its type.
- The geometric mean of nothing is `None`.
- `WRAPROWS` and `WRAPCOLS` check the size of what they make, as the other array functions do.
