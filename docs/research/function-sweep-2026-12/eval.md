# DNA Calc evaluator-dependent worksheet functions — repair review

**Scope** — 19 functions, the shared evaluator paths they use, and engine review findings F1–F3.

**Revision** — I started at `2dd2bd5eb`. The checkout advanced to `9b01dcf2f` during the reading. The intervening changes added the engine review tests and their documentation. The production evaluator and function implementations reviewed below were unchanged.

**Method** — Read-only source and evidence review. I changed nothing, built nothing, ran no tests and obtained no new Excel answers. Predictions below are hypotheses for verification in Excel for Windows.

## Executive findings

The sweep lists **216 discrepancies** under these 19 function names. That is a count of recorded rows, including volatile results, three apparently identical LET answers and some rows for which the current implementation already contains a candidate repair. It is not a measurement of the current revision.

Four repairs account for much of the work.

1. **Preserve unfinished evaluation across suspension.** F1–F3 are established implementation faults. The same lost-operation mechanism occurs in lifted lazy calls.
2. **Preserve the distinction between a scalar and a one-element array.** TEXTSPLIT and REGEXEXTRACT currently discard it. This explains failures attributed to TYPE, MAP, EXPAND, WRAPROWS, WRAPCOLS and INDEX, as well as several aggregates outside this family.
3. **Replace the collection of rules for arrays extracted from GROUPBY cells with a coherent representation of their scalar and array interpretations.** LET, LAMBDA, INDEX, IFERROR and the helper functions currently make overlapping decisions about that representation.
4. **Separate function execution from worksheet placement and from floating-point status.** RANDARRAY rejects arrays that are valid intermediate results. GROUPBY and PIVOTBY perform some validation and aggregation in an order that changes answers.

There is good evidence for retaining MDETERM's existing numerical algorithm. RANDARRAY's exceptional-bound algorithm is the least convincing numerical implementation in this family.

### Source abbreviations

All paths below are relative to the workspace unless otherwise indicated.

| Abbreviation | Path |
|---|---|
| `R` | `crates/calc-fml/src/eval/run.rs` |
| `E/` | `crates/calc-fml/src/eval/` |
| `C/` | `crates/calc-func/src/catalogue/` |
| `P/` | `crates/calc-func/src/ported/` |
| `D/` | `crates/calc-catalogue/src/` |
| `T/` | `crates/calc-func/tests/` |
| `V` | `crates/calc-value/src/value.rs` |
| `FS` | `crates/calc-func/src/float_status.rs` |
| `K` | `~/codex-runs/sweep280/known.md` |
| `L` | `~/codex-runs/sweep280/LIST.md` |
| `X/` | `tools/xtask-harness/cell-context/` |
| `Review` | `docs/architecture/review-2026-12-engine/DNA-Calc-Engine-Review.md` |

The ownership boundary follows `crates/calc-fml/CONTRACT.md:3–14` and `crates/calc-func/CONTRACT.md:3–13`. The shared argument-reader work is described in `~/codex-runs/argread1/report.md:305,382,392,455,462,473–476`. I exclude its general conversion and overflow representation work here.

---

## 1. Current implementations and special-casing

### LET

The compiler creates lexical slots, lowers each binding in sequence and emits `HandOn` for the final expression. `Store` applies `handed_on`, truncates the frame to the slot and stores the result. A local use clones that stored value.

Sources — `E/compile.rs:1919–1966`, `R:1565–1569,1600–1610`.

**Clear special-casing.** `handed_on` has distinct transitions for references, `GivenBack`, worked-out one-values, ordinary one-values, over-boxes and value-boxes. Some transitions discard the array interpretation and others change its accessibility. The same function serves a LET binding, a LET result and certain selected branches.

Sources — `R:5465–5506`, `V:555–583`.

The 249 UTF-16-unit declaration limit has an independent explanation involving the file prefix and measured neighbours. I would retain it. A1 versus R1C1 declaration ambiguity belongs in the existing notation reader.

Sources — `E/compile.rs:2463–2482`, `E/reading.rs:1–14`.

### LAMBDA

A closure retains its plan, block, arity, required count and captured locals. Invocation checks arity and recursion budget, binds arguments and omitted parameters in a new frame, then executes a child block.

Sources — `E/compile.rs:1969–2027`, `R:1611–1637,3760–3814,3938–4002,4125–4189`.

**Doubtful special-casing.** `lambda_over_one_value` evaluates the body on the whole argument and again on its scalar interpretation, with early exits based on whether the answer is computed, callable or itself a one-value. This risks duplicating effects and cannot retain either execution through an ordinary wait. `lambda_given` also constructs a new one-cell array carrying two interpretations.

Sources — `R:3826–3867,4102–4122,5433–5441,5536–5550`.

The recursion budget deserves protection. The current rule is `16,383` units, `1 + argc + waiting operands` per active call, plus the current arguments once more before admission. It was tested on several independently chosen recursion shapes. The older guide's `16,382` model has been refined by subsequent measurements.

Sources — `R:247–263,4165–4170`, `docs/research/last-bit-guide.md:203–206`, `crates/calc-fml/tests/acceptance/l1.rs:1886–1914`.

The separate default native call-depth ceiling of 64 is an implementation limitation. The configurable larger ceiling is 32,768. Neither is an Excel numerical rule. `R:218–243,3870–3879`.

### MAP

`source_items` preserves single-area references as individual cell references. Other sources become row-major item lists. The helper validates the callable, rejects later scalar sources, takes the maximum dimensions and emits `#N/A` where a source has no corresponding item. It retains the arguments and callback between slices.

Sources — `C/lambda_helpers.rs:114–136,158–219,222–269,554–589,638–676`.

**Clear special-casing.** The alternative one-value shape depends on whether the special input was the first source or a later source. The final alternative result can be fabricated as a grid of `#N/A` with only its first cell copied. An element-read flag determines whether the whole result becomes computed.

Sources — `C/lambda_helpers.rs:255–267,719–745`, `R:1746–1763`.

The later-scalar restriction has supporting evidence and should be retained pending contrary data. `T/captures/fn5_helper_boundaries/oracle.capture.json:456,478,500,985,1007,1029`.

### REDUCE

The helper processes its source row-major. A missing initial accumulator takes the first element and starts at the second. Otherwise it starts with the supplied accumulator. Unlike MAP and SCAN it can return an array, reference or callable accumulator.

Sources — `C/lambda_helpers.rs:273–325,602–604,638–661,681–712`.

**Clear special-casing.** The first accumulator, whether an element was read, whether the source was a one-value and whether the accumulator was made since a captured clock collectively determine whether the result is ordinary or carries a scalar alternative.

Sources — `C/lambda_helpers.rs:304–323,686–712`, `R:5443–5464`.

`REDUCE` is also in the formula-status clearing table. A required initial error can bypass that clearing through the generic handed-on-error logic. `FS:222–263,269–300,592–611`.

### INDEX

The kernel selects an area, checks selectors, uses the existing tolerant integer floor, distinguishes a single row from a column or rectangular matrix when column is omitted, and returns a reference, cell value or array selection.

Sources — `C/lookup.rs:1931–2061,2066–2115`, `D/lookup.rs:64–83`, `P/text_kernels.rs:31–34`.

**Clear special-casing.**

- A positive selector produces a picked-cell reference only when the selectors were written directly, or the source itself was a cell. `C/lookup.rs:2033–2049`.
- A scalar source with a zero selector becomes a boxed one-cell array. `C/lookup.rs:2052–2059`.
- An extracted nested array changes exposure according to its earlier computation history. `C/lookup.rs:2072–2086,2111–2115`, `V:585–602`.
- The evaluator independently tests omitted columns and exact numeric zero to decide if INDEX is an array-producing operation. This happens separately from the kernel's selector normalization. `R:2262–2284,5301–5312`.
- A lifted INDEX has its own reference extraction rule. `R:3286–3299`.

There is evidence for actual distinctions between selection forms. The doubtful part is the independent reconstruction of the selection's meaning in multiple layers.

### EXPAND

The adapter prepares the source, checks a one-cell reference error, reads dimensions, checks extent, then prepares a scalar pad. The reshape kernel copies the original rectangle and fills the rest, using `#N/A` by default.

Sources — `C/arrays.rs:1245–1281`, `P/dynamic_array_reshape_family.rs:383–430`.

**No clear input fitting.** The dimension and pad rules are plausible. The defects are early materialization and a producer that has already lost array identity.

The generated-shape ceiling of `1 << 20` cells is a resource refusal. The individual extent limits of 1,048,576 and signed 32-bit dimension admission are separate rules. `P/dynamic_array_reshape_family.rs:341–376,664–681`.

### WRAPROWS

The adapter prepares the source, unwraps a singleton reference and reads the count. The kernel requires a vector, truncates the count, limits the number of columns to the source length, then fills row-major.

Sources — `C/arrays.rs:355–383,1239–1241`, `P/dynamic_array_reshape_family.rs:509–576`.

**No clear fitting.** Check the signed 32-bit count ceiling. The scalar zero-count and shape precedence already have tests. `T/f3_arrays.rs:688–717,792–827`.

### WRAPCOLS

The same preparation and validation apply. The result has `min(count,length)` rows. Source item `i` goes to row `i % rows`, column `i / rows`.

Sources — `C/arrays.rs:365–383,1242–1244`, `P/dynamic_array_reshape_family.rs:579–600`.

**No clear fitting.** Both WRAP functions declare their count and pad as value arguments, so an array there changes the lifting operation. `D/ported.rs:623–624`, `R:3060–3093,3308–3327,5655–5663`.

### RANDARRAY

Dimensions use the tolerant floor. Bounds are validated, integer mode requires integral endpoints, and cells are drawn row-major. The ordinary decimal calculation is `min + unit * (max - min)`. Integer mode uses `min + floor(unit * (span + 1))` with a cap. A span that overflows uses a half-scaled expression.

Sources — `C/random.rs:15–25,173–241`.

**Clear special-casing.**

- `cols > 16,384` immediately gives `#SPILL!`, even for an intermediate result. `C/random.rs:196–198`.
- The exceptional-bound path separately handles magnitude, significand, `abs(min) < 2`, scaling by `2^-512` twice, integer-mode upper bound zero, reversed bounds using `floor(log2(bottom))`, and a negative output cap of `-1`. `C/random.rs:27–124`.
- Equal ordinary bounds avoid a draw only when there is no random provider. `C/random.rs:207–214`.
- A separate `1,048,576`-cell resource limit refuses larger allocations. `C/random.rs:126–127,199–201`.

Some of the exceptional behavior has measured interval support. The precise transformation and branch points are incompletely demonstrated. `T/f1_stats.rs:7825–7895`.

The engine uses a formula-keyed SplitMix64 stream and takes its upper 53 bits. That is DNA Calc's random provider. The sweep cannot establish Excel stream equality by comparing unrelated individual draws. `crates/calc-engine/src/random.rs:1–13,45–51`.

### GROUPBY

The function builds field and value tables, discovers the function list and orientation, validates arguments, filters rows, canonicalizes equal keys, calculates group aggregates and totals, sorts, and builds the result.

Sources — `C/grouping.rs:82–168,275–323,348–456,584–617,815–966`.

**Doubtful special-casing.**

- Automatic headers inspect the first value column's first two text states, then optionally all remaining rows. `C/grouping.rs:631–653`.
- The callable table orientation is inferred from the first row and first column. Further rows or columns can be ignored. `C/grouping.rs:128–150`.
- A callable receives the relative aggregate column only when its minimum arity is at least two. `C/grouping.rs:602–606`.
- A singleton reference error passes through `table` as a table cell. A direct error exits immediately. `C/grouping.rs:82–100`.
- The filter can broadcast one row, but its width is checked after its elements. `C/grouping.rs:297–323`.
- The aggregation traversal and sort traversal are separate. A group can be evaluated before the final order is established. `C/grouping.rs:858–902`.
- Suspended grouping restarts the traversal, recovering previous callbacks by ordinal. `C/grouping.rs:464–539`.

The error classes, exact numeric comparison, case-insensitive key handling and first spelling retention have recognizable purposes. Preserve these unless a discriminator fails. `C/grouping.rs:327–425`.

### PIVOTBY

Uses the GROUPBY machinery for both axes. Missing axes become a table with zero fields. It forms row and column groups, computes ranking values, constructs subtotal lines and evaluates the intersections with relative denominators.

Sources — `C/grouping.rs:1106–1255,1271–1419`.

**Doubtful special-casing.**

- Rows rank all levels, columns rank according to `abs(col_depth)-1`. `C/grouping.rs:1209–1250`.
- It calculates ranking aggregates over all members of the group even where no total column is shown. `C/grouping.rs:1242–1250`.
- Multiple value columns and one function cause all total/subtotal columns to become blank. `C/grouping.rs:1264–1265,1376–1379`.
- The first column name is positioned according to the pre-value-sort first group. `C/grouping.rs:1238–1241,1311–1332`.
- Empty intersections return empty text without invoking the aggregate. `C/grouping.rs:1380–1383`.

Some of these distinctions are explicitly measured. Each needs preservation or rejection on fresh combinations of fields, orientations and total settings.

### MDETERM

The catalogue requires a complete numeric matrix. The numerical kernel performs Doolittle LU factorization with partial pivoting, multiplies pivots in discovery order, and corrects the sign using permutation parity.

Sources — `C/math.rs:439–454,619–642`, `P/matrix_family.rs:21–146`.

**No clear fitting.** The high-word-zero checks and asymmetric treatment of subnormal intermediates are unusual but have independent tests. The one-cell determinant is returned as the first pivot without multiplying by one. `P/matrix_family.rs:38–79,98–126`, `T/f1_math.rs:804–816,848–875`.

The reason for the 22 recorded failures needs to be established at the status and publication boundary before touching LU.

### MUNIT

Truncates the dimension, rejects values below one, checks its own allocation limit, and creates an identity matrix by testing `i % (size + 1) == 0`.

Sources — `C/math.rs:475–497`, `C/kit.rs:499–505`.

**No fitting.** Its materialization limit is `2^25` cells on 64-bit platforms and `2^22` otherwise. This is an implementation limit. The lifted `{2,3}` and `{0,2}` cases have recorded Excel answers in `T/captures/fn2_questions/oracle.capture.json:824–832,1783–1791`.

### FREQUENCY

Collects numeric data, propagates data errors, collects numeric bins, ignores held bin errors and ends the bin list at a nested array. An empty numeric bin list supplies a zero bin. Each data value goes to the smallest bin greater than or equal to it, with the first equal bin winning. Counts are returned in original bin order plus an overflow bucket.

Sources — `C/statistics.rs:631–672,929–955`.

**No clear fitting.** Exact binary64 comparisons have specific evidence. The special treatment of a nested array and the zero-bin default have recorded explanations. `C/statistics.rs:649–656,969–984`.

The two known failures arise before counting.

### TYPE

Returns 1 for numbers and blanks, 2 for text, 4 for logicals, 16 for errors, 64 for ordinary arrays and multi-cell ranges, and 128 for compound values. A boxed array is classified from its first element.

Sources — `C/information.rs:382–422`, `D/information.rs:43–49,107–116`.

**Doubtful special-casing.** The boxed-array exception is justified for some extracted values, but passes its first element to a scalar-only classifier. Another array there becomes a typed refusal. `C/information.rs:72–84,391–394,407–421`.

### N

Applies the conversion individually over arrays. It descends through nested first elements. Numbers retain their value, logicals become 1 or 0, text and blanks become zero, errors propagate and compound values give `#VALUE!`.

Sources — `C/information.rs:289–338,429–469`.

**Doubtful special-casing.** Array exposure is reconstructed after element conversion. The explicit subnormal pass-through has a conflicting witness in the sweep. `C/information.rs:330–338,457–461`, `T/acceptance.rs:2243–2261`.

### ISERROR

Runs a scalar predicate on the admitted value and recognizes all worksheet errors. A callable or image is distinguished from its underlying representation. Array behavior is provided by the evaluator.

Sources — `C/information.rs:72–98,125–133`, `D/information.rs:93`, `R:4318–4340`.

**No clear fitting.** The main risks are inherited from the evaluator's lifting, boxed-result and suspension rules.

### IF

The lazy kernel requests the condition, selects the branch, and requests only that branch for a scalar condition. False without a third argument returns logical FALSE. It records the condition's floating-point effect once.

Sources — `C/logical.rs:75–99`, `R:3375–3434,3571–3621`.

**Doubtful special-casing in the evaluator.** When arguments carry alternative interpretations, all remaining argument blocks may be requested. The lifted path evaluates the branches, then selects per element. Computed-array marks and the selected value's exposure are reconstructed afterward.

Sources — `R:3467–3487,3517–3567,3682–3757,5365–5383`.

### IFERROR

The kernel requests its fallback only when the first value is a caught worksheet error, excluding compound values. The evaluator handles arrays and performs separate scalar and array evaluations for some extracted values.

Sources — `C/error_fallback.rs:38–91`, `R:2595–2621,3489–3567,3607–3621`.

**Clear special-casing in the evaluator.** The conditions involving `is_one_value_worked_out`, `is_one_value_handed_on`, `ranges`, `worked`, `GivenBack`, `OverBox` and `ValueBox` determine which later consumers see an array. The fallback can also be evaluated before it is established that any cell needs it.

Sources — `R:3492–3505,3545–3565,3612–3617,5577–5617`, `V:555–583`.

---

## 2. Known wrong answers grouped by cause

I use **certain** for a source-level contradiction or a reproduced fault, **probable** for a strong explanation that still needs a discriminating Excel answer, and **open** where the recorded rows do not identify the operation responsible.

### A. An unfinished lifted operation is replaced by its input — certain

**F1, dc-6l85e.**

The reviewed workbook produces 55 on its first calculation and 100 on its second for `SUM(INDIRECT("B2:B3")*10)`. Addition produces 11 instead of 12. The incorrect first result was validated.

`Review:106–115,153–159,410`.

The fault is identifiable in the current code.

1. `R:3229–3231` puts an unread cell identity into the result instead of retaining the pending operator.
2. `R:1718–1722,1316–1317` saves and reuses the block result.
3. `E/cells.rs:255–288` replaces the marker with the raw input.
4. `R:815–835` can complete the formula after this replacement.

There is a second copy of the problem at `R:3729–3731`. A lifted IF or IFERROR pushes the first unread element found across its arguments and skips the selection itself. An unselected unread branch can therefore influence the result.

The ignored regression is `crates/calc-engine/tests/engine_review.rs:170–207`. It checks multiplication and addition with both scheduler budgets. The existing retry comparison is at `E/run/tests/retry.rs:244–335,405–453`.

### B. A function-valued call loses its child — certain

**F2, dc-ns39b.**

Direct MAP returns `{6;7}` after the gated B3 becomes 5. MAP invoked through LET fails a debug assertion and was observed to return scalar 5 in release.

`Review:161–165`.

`R:3779–3790` calls the synchronous wrapper at `R:1892–1910`. That wrapper supplies `&mut None` and unlimited quantum, then asserts completion. Unlimited CPU does not make a missing producer available.

The callback route at `R:4131–4149` repeats this assumption. Two further synchronous routes explicitly refuse a suspended callback at `R:2645–2659,4107–4120`.

The direct resumable route already has the necessary state at `R:2303–2314,2359–2384,5755–5796`.

The F2 test is in bead `dc-ns39b`, `.beads/issues.jsonl:2562` at the reviewed revision. Its intended location is `E/run/tests/retry.rs`. The review README confirms why it is separate from the engine tests at `docs/architecture/review-2026-12-engine/README.md:9–15,31–33`.

### C. A scheduler slice resets function history — certain

**F3, dc-nkkyu.**

The reviewed WEEKNUM formula returns 11 with unlimited budget and `#NUM!` with a budget of one evaluation.

`Review:167–177`.

`R:679–681` constructs a new `SharedWeek` for every slice. Its constructor initializes `elements`, `elements_read_fresh` and `elements_history`. The element state maintained at `R:108–127,2941–2958` therefore disappears.

The engine preserves the scalar pass state separately. `crates/calc-engine/src/recalc.rs:559–588,615–617,7562–7569,7812`.

The ignored test is `crates/calc-engine/tests/engine_review.rs:209–224`. The existing scalar-state test at `crates/calc-engine/tests/acceptance.rs:8041–8066` does not exercise this element register.

There are two related risks worth fixing in the same state audit.

- `R:697` resets `element_read` each slice, though helper classification consumes it at `C/lambda_helpers.rs:638–650,719–745`.
- `R:2880–2887` resets callback iteration numbering, which is used at `R:5773–5779`.

These are source-level risks. I have no recorded failing workbook for either.

### D. A one-cell array becomes a scalar — certain

The strongest common cause in the sweep.

| Recorded rows | Failure |
|---|---|
| `K:4430–4443,4446–4458` | TYPE reports 1, 2 or 4 where Excel reports 64 |
| `K:270–271,274–279,3934,804–806` | A TEXTSPLIT pad is accepted instead of giving `#VALUE!` |
| `K:3980–3981` | MAP rejects the later source instead of producing a padded array |
| `K:4570–4573,4576–4577` | WRAP produces the whole reshaped array where Excel returns only its first result |
| `K:91,93,97,147–149,3984,4227–4233` | Aggregates treat held numeric text as direct text |
| `K:4419,4421–4423` | Nested TEXTSPLIT accepts an array pad |

The two destructive branches are `C/text_format.rs:554–556` and `C/text_format.rs:975–978`. They turn a one-element grid or regex result into plain text.

The consequences follow directly from existing code. EXPAND rejects array padding at `P/dynamic_array_reshape_family.rs:386–395`. MAP admits later arrays at `C/lambda_helpers.rs:243–249`. WRAP lifts value parameters and the evaluator takes the first element of each array-valued invocation at `R:5655–5663`.

**Repair the producers first.** Preserve a 1×1 array for TEXTSPLIT and REGEXEXTRACT modes 1 and 2. Preserve scalar mode 0.

Some current direct tests assert scalar text for a single split. `T/f2_text.rs:2787–2789` uses the strictly scalar helper at `T/f1_support/mod.rs:290–297`. Replace those assertions with independently supported shape-and-content assertions. Keep the content checks.

### E. Nested array interpretation is lost between producer and consumer — certain mechanism, probable Excel rule

One common intermediate occurs throughout the sweep.

```excel
=TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2))
```

The value can spill vertically as `{6;1;8}` while a consumer can see only 6. This distinction is independently documented at `C/host_facts.rs:585–600` and `D/arguments.rs:90–121`.

| Recorded rows | What they distinguish |
|---|---|
| `K:3913–3924` | N's work over the whole array versus the interpretation seen by ROWS, including another use of the same LET binding |
| `K:3925–3927,3942–3955` | Helper results that Excel accepts as individual cells but DNA Calc rejects as nested arrays |
| `K:3928–3929` | FILTER using a mask returned through a LAMBDA and IFERROR |
| `K:3938–3941` | LAMBDA returning IFERROR/IFNA over an argument, including a sliced argument |
| `K:794,807–812` | INDEX selection using a scalar interpretation where Excel used the whole calculation |
| `K:3906` | LAMBDA returning an OFFSET reference with a different interpretation |
| `K:4444–4445` | TYPE encountering an array inside a boxed array |
| `K:158–161,180–181` | Related reference and box failures outside the named family |

The current implementation creates and transforms these interpretations in numerous places.

- GROUPBY holds the result at `C/grouping.rs:607–616`.
- INDEX extracts it at `C/lookup.rs:2072–2079`.
- The value layer changes exposure at `V:543–602`.
- TRANSPOSE performs a special conversion at `C/host_facts.rs:596–600`.
- Admission chooses interpretations at `R:1994–2025,5038–5107,5257–5277`.
- Selection and closure calls modify them again at `R:2595–2621,3826–3867,5485–5617`.

**The helper fault has a particularly narrow location.** `C/lambda_helpers.rs:188–205` accepts an array only if its physical shape is 1×1. It does not consider whether a larger physical array has a valid scalar interpretation. `C/lambda_helpers.rs:664–668` consequently returns `#CALC!`.

Ordinary multi-cell callback results really can be invalid. Excel's recorded SCAN returning `{7}` gives two 7s, whereas returning `{7,8}` gives `#CALC!`. `T/captures/fn5_helper_boundaries/oracle.capture.json:360–384,889–913`.

The replacement must distinguish a genuine nested array from an array carrying one value. Simply taking every callback's top-left cell would introduce new errors.

### F. INDEX's selection form and the interpretation of its selectors disagree — probable

`K:794,807–812` distinguishes explicit selectors, computed selectors, references and omitted selectors. The same intermediate value can give a successful third-row selection or `#REF!`.

`C/lookup.rs:1943–1961,1999–2015,2039–2059` computes the actual selection. `R:5308–5312` predicts it separately using raw argument values. `R:2262–2302,2494–2552` subsequently chooses between the whole and scalar results.

There is already contrary evidence to a universal whole-array rule. The comments at `R:2441–2452,5301–5307` describe both successful whole-row selections and scalar selections giving `#REF!`.

The scalar-box cases at `K:814,15` appear to have a candidate fix in `C/lookup.rs:2052–2059`, `C/information.rs:330–338` and `R:785–789,1875–1878`. Verify them before making further changes.

### G. GROUPBY and PIVOTBY validate tables and filters in the wrong order — certain for the recorded distinctions

**Singleton fields and values.** `K:751–757,4121–4122` shows a referenced erroneous field producing `#VALUE!` in Excel, while an erroneous singleton value can propagate its own error. A header containing an error also needs separate validation.

The current generic `table` at `C/grouping.rs:82–107` cannot express those role-specific distinctions.

**Filter precedence.** `K:758–761,4123` shows the singleton filter error winning over conflicting domain checks. GROUPBY checks height, headers, sort and relationship before the filter. PIVOTBY checks the value/function pairing before it.

Sources — `C/grouping.rs:821–854,1127–1150`.

**Malformed filter shape.** `K:4120` gives `#VALUE!` for a horizontal error-containing filter where the current code encounters `#N/A` first at `C/grouping.rs:307–318`.

There is contrary GROUPBY evidence for reading some horizontal errors before checking width at `C/grouping.rs:289–296`. Do not reverse the shared check unconditionally.

### H. Aggregation order and sorting are observable — probable

The additional ARRAYTOTEXT rows matter even though the sweep attributes them to another function.

- `K:68–76,77–85` show a floating-point error in a different group or missing entirely.
- `K:86–88` show row order reversed for SUM, AVERAGE and STDEV.S with the total column suppressed.

The current GROUPBY implementation computes aggregates in first-encounter order before sorting at `C/grouping.rs:858–902`. PIVOTBY computes aggregate ranking values at `C/grouping.rs:1242–1250` and evaluates output cells again at `C/grouping.rs:1360–1408`.

A plausible explanation for the no-total-column cases is that Excel ranks by the first displayed value column when no total column exists. The recorded ties and changed order support asking this question. They do not establish the rule for every layout.

The current special `blank_totals` behavior at `C/grouping.rs:1264–1265,1376–1379` also needs a fresh measurement against `K:73`.

### I. EXPAND materializes a reference before it can reject its shape — certain

`K:268–269,273` uses `A:Q` as the source or pad. Excel returns `#VALUE!`. DNA Calc refuses the allocation.

`C/arrays.rs:96–112,1246–1277` calls `grid`, which rejects a reference above `GRID_LIMIT` at `C/kit.rs:578–585`. Seventeen complete columns exceed the 64-bit limit of `2^24` cells.

Use the reference's extents to decide an impossible expansion or a non-scalar pad without allocating it. Preserve the measured order for competing dimensional errors.

### J. RANDARRAY confuses an intermediate array with a placed spill — certain

`K:134` records `COLUMNS(RANDARRAY(1,16385,1,1)) = 16385`. `K:795` records successful selection of the 16,385th column.

`C/random.rs:196–198` returns `#SPILL!` too early.

The direct-kernel test at `T/f3_arrays.rs:620–633` currently expects `#SPILL!`. Separate the kernel shape assertion from the actual sheet-placement assertion. EXPAND already has an intermediate 16,385-column test at `T/f3_arrays.rs:666`.

The existing placement model is `crates/calc-engine/src/spill.rs:54–75`.

### K. RANDARRAY volatile rows, exceptional bounds and missing status classification

Three different problems are mixed together.

1. **Independent random draws — no demonstrated defect.** Many rows in `K:4151–4160,4164–4180,4183–4191` compare unrelated volatile draws, including ordinary large integer intervals. Comparing the sampled numbers directly provides no usable correctness verdict.
2. **Exceptional-bound transformation — open.** Some recorded supports differ, including a nonpublishable infinity at `K:4157`. The relevant formulas are in `C/random.rs:79–124`. The current range tests establish useful constraints but do not identify a unique transformation.
3. **Status classification — certain omission.** `K:4161–4163,4181–4182` gives an unmodelled function fault. RANDARRAY is absent from the formula status tables. `FS:369–389,565–625`. Excel's 1 and 11 results suggest it passes the raised status through. Confirm with constant bounds.

The two near-one bank rows at `K:4192–4193` are also missing-provider cases to check separately. `C/random.rs:15–24`. The tolerant dimension floor already exists.

### L. FREQUENCY admits missing data and reference-valued bins — certain

`K:698–699`.

- Missing data reaches `C/statistics.rs:634–647` and is silently ignored, producing a zero vector.
- Reference-valued bins from OFFSET are converted to first-cell numbers before the function sees them. `D/ported.rs:330`, `R:2044–2053,2169–2175`.

The second failure is especially important because the earlier reading suggested that the kernel silently dropped references. The current evaluator explicitly dereferences them.

Reject a missing data argument where Excel requires one, and give the bins argument an appropriate reference-array policy after testing whether Excel rejects the entire input or particular elements. Preserve ordinary ranges.

### M. N on subnormal cell values — certain disagreement, open cause

`K:4013–4031` records 19 `#NUM!` answers where DNA Calc obtains scaled finite values, including `±2^-52`, `1/16` and `1/32`.

`C/information.rs:457–461` explicitly preserves a subnormal. `T/acceptance.rs:2243–2261` checks that N preserves the least negative subnormal when supplied directly, and that multiplication can scale such a number back into the normal range.

These two bodies of evidence conflict. The swept formulas use cell references. Do not add a blanket subnormal rejection. Separate what the referenced producer stores, what N returns and what the subsequent multiplication consumes.

### N. MDETERM's singleton result and floating-point status — open

All 22 MDETERM rows at `K:3989–4010` involve exceptional one-cell sources. The last two include the precise returned word `7ff1ccf385ebc8a0`.

The current code intentionally preserves the first pivot unchanged and publishes it with `out_chosen`. `P/matrix_family.rs:98–126`, `C/kit.rs:393–401`.

There is directly conflicting evidence at `C/math.rs:443–453` and `T/f1_math.rs:857–875` for clear-status direct references, VSTACK and negated values. MDETERM is in the checked status table at `FS:614–624`.

The correct discriminator is the state immediately before the call, including whether the preceding expression performed an operation that raised status. I cannot establish from the sweep whether all the D-cell layouts represent the same stored word and status.

### O. Other attributed status and entry cases

| Evidence | Likely owner and confidence |
|---|---|
| `K:272` | EXPAND's dimension-conversion failure and status ordering. `C/arrays.rs:511–531,1257–1261`, `FS:256–300`. Probable. |
| `K:4208` | REDUCE initial error bypasses function entry. `FS:222–263,269–300`, `C/lambda_helpers.rs:287–303`. Probable. |
| `K:796–803` | HSTACK carries exceptional cells that were not selected. Look at status during array construction and later ROUND. `C/arrays.rs:1211–1219`, `FS:574–576,621–623`. Open. |
| `K:813` | LOGEST's flag behavior. The implementation explicitly documents inconsistent direct exceptional-flag results. `C/statistics.rs:783–817`. Leave with regression ownership. |
| `K:3930–3931` | COTH flushes a negative subnormal before choosing the sign under raised status. Its own comment calls this unconfirmed. `C/math.rs:156–170`. Strong candidate outside this family. |
| `K:3932–3933` | ABS/comparison of exceptional values. The LET binding alone does not explain them. `R:1600–1610`, `K:3–14`. |
| `K:3935–3937` | The two displayed numbers have identical bits. Check notation, stored formula, entry and result form separately. `E/reading.rs:1–14`, `X/functions-money-r14-nm4.json:1–4`. |
| `K:4415` | Additional WRAPROWS count/error case, attributed to TEXTJOIN. `C/arrays.rs:365–383`, `P/dynamic_array_reshape_family.rs:509–550`. Needs its original E2 layout. |

MUNIT, IF, IFERROR and ISERROR have no dedicated wrong-answer sections in the supplied sweep. They remain incompletely exercised according to `L:465,582–583,589`. TYPE is mentioned in a fixed summary and is separately listed as open at `L:309,345`. Treat the open rows as the working inventory.

---

## 3. Replacement design

### 3.1 Keep pending operations in the continuation

Extend the existing `BlockCursor` and `PendingCall`, `R:283–298,429–450`. There is no need for a second evaluator.

A pending lifted operation needs to retain the following information.

- Its target, admitted arguments, result shape and current element position.
- Completed output cells and any outstanding element computations.
- The operation's operands, including multiple pending reads and its selected lazy branch when applicable.
- Its active kernel scratch and child continuation.
- The occurrence identifiers and state already consumed by that activation.

An unread source can remain a lazy input. Once an operation is applied to it, the result must represent unfinished work until that operation completes.

Use two cases.

1. For a demanded element, suspend before executing the operation until the necessary inputs are available.
2. For arrays whose cells may never be demanded, retain a deferred element calculation with its operation and operands. INDEX, ROWS and shape consumers must be able to avoid unused calculations.

The second case matters for `R:2737–2767,4477–4513` and the self-spill accommodation in `E/cells.rs:249–255`.

Keep the existing `MissingInput` distinction, continuation progress, effects and typed faults. `R:275–281,386–427,1685–1712`.

For F2, use the ordinary resumable invocation regardless of whether the target came from a function token or a function value. Retain the callee removal as a completion action. The helper callback routes should use the same retained invocation mechanism.

For F3, store the element history, freshness and historical-read flags in the activation. Reconstruct the borrowed access to the engine's pass register each slice. A new formula activation starts a new element history. Merely yielding does not.

### 3.2 Give array interpretation one owner

The existing value model already has most of the necessary information. Refactor its transitions around the operations that create or consume an interpretation.

| Operation | Required distinction |
|---|---|
| Produce a scalar | A scalar, including an error, blank or callable |
| Produce an array | A real rectangle, even when its extent is 1×1 |
| Hold an array inside an aggregate cell | A contained array with its extraction behavior |
| Select a cell or slice | Preserve the actual selection form and reference identity |
| Extract a contained value | Preserve any valid scalar interpretation and the whole array |
| Bind or return a value | Preserve the existing interpretations and record the binding boundary |
| Consume a value | Choose its interpretation from the consumer's declared operation |
| Publish a result | Apply legacy intersection, dynamic spill or the appropriate scalar-result rule |

The important invariant is that the physical extent alone cannot tell whether an array supplies one scalar, and a function's name alone cannot tell what its consumer requested.

Centralize these transitions around `V:431–602`. Replace the overlapping transformations in `R:5038–5107,5239–5350,5433–5642` and `C/information.rs:330–338` incrementally.

The existing tables at `D/arguments.rs:80–143` are useful evidence. Retain measured per-function semantics until a smaller rule survives fresh tests. In particular, the formula-wide `CELL` exception at `D/arguments.rs:124–135` and `E/mod.rs:554–568` deserves an explicit test for an unexecuted CELL call.

**Avoid calculating an effectful expression twice just to discover its scalar interpretation.** The current dual executions at `R:2393–2418,2494–2509,3826–3849` make this a real design constraint. Evaluate only the requested interpretation where possible. Where both are required, share the semantic occurrence and retain both unfinished computations.

### 3.3 Make selector semantics explicit

Have INDEX's existing selector logic return a selection description alongside its selected value. It should distinguish cell, row, column, entire area and reference identity, using normalized selectors.

Remove the evaluator's separate raw-zero and omitted-column prediction after the new description is verified. Preserve the direct-versus-computed distinction provisionally. `C/lookup.rs:1943–2059`, `R:5301–5312`.

### 3.4 Use one grouping plan and an explicit aggregation cursor

Keep the comparison, grouping and layout machinery. Split its work into phases.

1. Classify field, value, function and filter inputs, preserving role and singleton origin.
2. Validate shape and controls in the measured precedence.
3. Produce groups and a description of displayed rows, columns, totals and sorting dependencies.
4. Evaluate required ranking aggregates and output aggregates in measured occurrence order.
5. Retain the current aggregation and child across waits.

Current grouping reconstructs all previous work and substitutes completed callback results by ordinal. `C/grouping.rs:464–539`. The replacement should carry the actual position and arguments of the pending call. This also makes status and callback ordering testable.

### 3.5 Numerical kernels

#### MDETERM — preserve the current algorithm

The likely source is the ported OxFunc matrix family and its subsequent Excel measurements. I find no evidence for replacing it with a different determinant algorithm.

The program to protect is as follows.

1. Require a nonempty square numeric matrix.
2. In column `k`, search downwards for the largest absolute pivot. Retain the earlier candidate when the increase has a zero high word.
3. Swap whole rows and permutation entries.
4. Take the first pivot directly. For each subsequent pivot, multiply it into the determinant using a stored x87 multiplication before testing for a zero pivot.
5. For each row beneath the pivot, skip a signed high-word-zero entry. Otherwise reject division by a subnormal pivot.
6. Store the quotient, then separately store each product and subtraction. Products and quotients flush underflow to positive zero. Elimination subtraction preserves a subnormal difference.
7. Correct the sign for odd permutation parity.

Sources — `P/matrix_family.rs:17–146`, `P/real_policy.rs:23–30`, `C/kit.rs:301–306`.

Evidence worth preserving:

| Case | Recorded result or existing exact test |
|---|---|
| `{1,2;3,4}` | `c000000000000000`, exactly −2. `T/captures/catalogue/sections/prefix_metadata.capture.json:376–377,1229–1230` |
| Typed 5×5 Hilbert matrix | `3d907d54bf0d02b1`. Reported in `P/matrix_family.rs:86–90` |
| One computed subnormal | `0008000000000000` and `0000000000001000`. Reported in `P/matrix_family.rs:98–101` |
| `{2,q;2,1.5q}` with `q=2^-1022` | Exactly `q`. `T/f1_math.rs:848–855` |
| Near-tied pivot increase of `2^-1074` | `#NUM!`. `T/f1_math.rs:804–816` |
| Exceptional singleton under clear status | `7ff1ccf385ebc8a0`. `T/f1_math.rs:857–875` |

The ordinary 2×2 test currently uses a tolerance at `T/f1_math.rs:903–907`. Strengthen it to exact bits using the recorded capture.

#### RANDARRAY — retain the provider interface, re-establish the transformation

For ordinary finite bounds the natural candidate remains affine interpolation, followed in integer mode by an inclusive discrete interval transformation. The current finite and overflowed-span branches are at `C/random.rs:207–235`.

For exceptional bounds the current code resembles exponent normalization followed by interpolation or a signed draw over a power-of-two interval. Its evidence supports some intervals. It does not establish the underlying algorithm or its precise operation order.

The significant candidate boundaries are:

- Integral versus nonintegral endpoints.
- `max-min` becoming nonfinite.
- A discrete width approaching `2^53`.
- The ordinary lower bound crossing `±2` for an exceptional upper bound.
- The normalized lower endpoint crossing the normalized upper endpoint.
- A power-of-two change in the exceptional reversed interval.

The specific `log2().floor()` computation at `C/random.rs:105–106` is particularly questionable near exact powers of two. A binary exponent extraction would be a cleaner candidate **if** Excel's adjacent-endpoint measurements establish a binade rule.

I would not replace this with a guessed named Excel random-number generator. The available evidence cannot identify one. A fixed provider can establish DNA Calc's transformation and draw order. Live Excel can establish deterministic endpoints, support and error behavior.

#### FREQUENCY — preserve the count algorithm

The current minimum-qualifying-bin scan naturally explains unsorted bins, duplicate bins and exact adjacent-double behavior. `C/statistics.rs:943–955,969–984`.

There is no demonstrated reason to replace its arithmetic.

---

## 4. Questions for Excel

Use Formula2 in a clean Windows workbook, capture `Value2` bits, result type, spill extent and every spill cell. Repeat entry-sensitive cases through the stored-file route and legacy entry separately. The hypotheses below should be frozen before capture.

`?` marks a prediction for which the existing evidence is insufficient.

### A. Suspension and lazy evaluation

Set B2 and B3 to 5. For the cold dynamic case make B3 `=C3+0`, C3 `=D3+0`, D3 `5`. In the evaluator's gated-reader tests delay B3, then delay both cells in either order.

| Formula | Prediction |
|---|---|
| `=SUM(INDIRECT("B2:B3")*10)` | 100 |
| `=SUM(INDIRECT("B2:B3")+1)` | 12 |
| `=SUM(--(INDIRECT("B2:B3")=5))` | 2 |
| `=SUM(IF(INDIRECT("B2:B3")=5,10,3))` | 20 |
| `=SUM(IF({TRUE;FALSE},B2:B3,7))` | 12 |
| `=SUM(IFERROR(10/(B2:B3-5),7))` | 14 |
| `=INDEX(B2:B3*10,1)` | 50, without needing the second transformed cell |
| `=MAP({1;2},LAMBDA(x,x+B3))` | `{6;7}` |
| `=LET(f,MAP,f({1;2},LAMBDA(x,x+B3)))` | `{6;7}` |
| `=LET(f,REDUCE,f(0,{1;2},LAMBDA(a,v,a+v+B3)))` | 13 |
| `=IF(FALSE,1/0,7)` | 7 |
| `=IF(FALSE,9)` | FALSE |
| `=IF(TRUE,,9)` | 0 |
| `=IFERROR(4,1/0)` | 4 |
| `=IFERROR({#N/A;2;#DIV/0!},{7;8;9})` | `{7;2;9}` |
| `=ISERROR({#N/A;0;#VALUE!})` | `{TRUE;FALSE;TRUE}` |
| `=ISERROR(LAMBDA(x,x))` | FALSE |

For B3 blank, `SUM(B2:B3*10)` should be 50. For B3 `#N/A`, it should be `#N/A` and `SUM(IFERROR(B2:B3*10,7))` should be 57.

The cold/ready and quantum comparisons are DNA Calc tests. Excel establishes the reference answers. Add a counted UDF and a deterministic random source to the existing retry driver. Check occurrence count, arguments, order and returned values, including one callback before the wait.

Sources — `Review:153–177`, `E/run/tests/retry.rs:117–139,370–397,405–453`, `R:8256–8272`.

For WEEKNUM use a 1900-date workbook and run the following individually.

| Formula | Prediction |
|---|---|
| `=WEEKNUM(45000,{99;99})` | `#NUM!` in both positions with a known-empty register |
| `=0*SUM(WEEKNUM(45000,{1;1}))+WEEKNUM(45000,{99;99})` | `{11;11}` |
| `=0*SUM(WEEKNUM(45000,{1;1}))+0*SUM(SEQUENCE(2048))+WEEKNUM(45000,{99;99})` | Same |
| `=0*SUM(WEEKNUM(45000,{1;1}))+WEEKNUM(45000,99)` | `#NUM!` |

The important invariant is equality under all scheduler cuts. Excel's initial invalid-return-type behavior should be captured independently. `R:69–127`, `C/dates.rs:438–461`.

### B. One-cell array identity

| Formula | Prediction |
|---|---|
| `=TYPE("p")` | 2 |
| `=TYPE({"p"})` | 64 |
| `=TYPE(TEXTSPLIT("p",","))` | 64 |
| `=TYPE(TEXTSPLIT(",p,",",",,TRUE))` | 64 |
| `=TYPE(TEXTSPLIT("p",,";"))` | 64 |
| `=TYPE(LEN(TEXTSPLIT("p",",")))` | 64 |
| `=TYPE(N(TEXTSPLIT("p",",")))` | 64 |
| `=TYPE(IFERROR(TEXTSPLIT("p",","),0))` | 64 |
| `=TYPE(REGEXEXTRACT("a1","[0-9]",0))` | 2 |
| `=TYPE(REGEXEXTRACT("a1","[0-9]",1))` | 64 |
| `=TYPE(REGEXEXTRACT("a1","([0-9])",2))` | 64 |
| `=SUM(TEXTSPLIT("123",","))` | 0 |
| `=SUM(REGEXEXTRACT("a1","[0-9]",1))` | 0 |
| `=MAP({1,2},TEXTSPLIT("q",","),LAMBDA(x,y,x&y))` | `{"1q",#N/A}` |
| `=MAP({1,2},"q",LAMBDA(x,y,x&y))` | `#VALUE!` |
| `=EXPAND({1},1,1,TEXTSPLIT("q",","))` | `#VALUE!` |
| `=WRAPROWS({4,5,6},2,TEXTSPLIT("x",","))` | 4 |
| `=WRAPCOLS({4,5,6},TEXTSPLIT("2",","),"x")` | 4 |
| `=TYPE(WRAPCOLS({4,5,6},2,TEXTSPLIT("x",",")))` | 64 ? |
| `=TYPE(@TEXTSPLIT("p",","))` | 2 |

Fresh discriminators should also substitute `TAKE`, `FILTER`, `TRANSPOSE`, `INDEX` and `IF` as producers of 1×1 arrays. This guards against an overbroad scalarization rule.

Sources — `K:270–279,3980–3981,4430–4458,4570–4577`, `C/text_format.rs:539–565,975–1033`.

### C. LET, LAMBDA, INDEX and held GROUPBY values

Define worksheet names for these expressions for convenience, then repeat key cases with the expressions inlined. Named and inline syntax may matter.

```excel
B = INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2)
U = TRANSPOSE(INDEX(GROUPBY({"m";"n"},{4;6},LAMBDA(x,{6,1,8}),0,0),1,2))
```

For the strongest LET tests, bind `u` directly to the second expression in the formula.

| Formula | Prediction |
|---|---|
| `=TYPE(B)` | 1 |
| `=N(B)` | `#VALUE!` |
| `=SUM(N(B))` | 15 |
| `=U` | `{6;1;8}` |
| `=ROWS(U)` | 1 |
| `=ROWS(U+0)` | 3 |
| `=SUM(U)` | 6 |
| `=SUM(U+0)` | 15 |
| `=LET(t,U,ROWS(N(t))&","&ROWS(IFERROR(t,0)))` | `"3,3"` |
| `=LET(t,U,ROWS(IFERROR(t,0))&","&ROWS(N(t)))` | `"3,3"` |
| `=LET(t,U,z,ROWS(IFERROR(t,0)),ROWS(N(t)))` | 3 |
| `=LET(t,U,ROWS(N(t)))` | 1 ? |
| `=LET(t,U,ROWS(LAMBDA(v,IFERROR(v,0))(t)))` | 3 |
| `=LET(t,U,SUM(LAMBDA(v,IFERROR(v,0))(t)))` | 15 |
| `=LET(t,U,ROWS(LAMBDA(v,IFNA(v,0))(TAKE(t,-2))))` | 2 |
| `=LET(t,U,SUM(MAP({1;2},LAMBDA(v,t))))` | 12 |
| `=LET(t,U,SUM(MAP({1;2},LAMBDA(v,SORT(t)))))` | 12 |
| `=LET(t,U,SUM(SCAN(0,{1;2;3},LAMBDA(a,v,t))))` | 18 |
| `=LET(t,U,COUNT(SCAN(0,{1;2;3},LAMBDA(a,v,t))))` | 3 |
| `=LET(t,U,ROWS(FILTER(t,LAMBDA(z,IFERROR(z,0))({1;0;1}))))` | 2 |
| `=MAP({1;2},LAMBDA(v,{6;1;8}))` | `#CALC!` |
| `=REDUCE(0,{1;2},LAMBDA(a,v,{6;1;8}))` | `{6;1;8}` ? |
| `=LET(t,U,ROWS(REDUCE(t,{1;2},LAMBDA(a,v,a))))` | 1 ? |
| `=LET(t,U,ROWS(REDUCE(t,{1;2},LAMBDA(a,v,a+0))))` | 3 ? |

The critical pair is an isolated `ROWS(N(t))` against the same computation with another whole-array consumer present, including an unused LET binding. If the answers differ, a purely local admission model is insufficient. Test an unexecuted branch as well.

```excel
=LET(t,U,IF(TRUE,ROWS(N(t)),ROWS(IFERROR(t,0))))
```

Prediction — 3 if the dependency is determined from the compiled expression, 1 if only executed consumers matter. My tentative prediction is 3.

Sources — `K:3913–3929,3938–3955`, `R:3826–3867,5470–5485`, `C/lambda_helpers.rs:188–205,686–745`.

For INDEX use A1:A5 containing 10,20,30,40,50 and B1:B5 containing 1,2,3,4,5.

| Formula | Prediction |
|---|---|
| `=INDEX(U,2)` | 1 |
| `=INDEX(U,2,1)` | `#REF!` |
| `=INDEX(U,2+0,1)` | 1 |
| `=INDEX(U,B2,1)` | 1 |
| `=INDEX(U,2,B1)` | 1 |
| `=INDEX(U,2,0)` | 1 |
| `=INDEX(U,0,1)` | `{6;1;8}` |
| `=INDEX({10;20;30;40},COUNT(U),1)` | 30 |
| `=INDEX(A1:A5,COUNT(U))` | 30 ? |
| `=ROW(INDEX(A1:A5,COUNT(U)))` | 3 |
| `=LAMBDA(y,y)(OFFSET(A1,COUNT(U),0))` | 40 |
| `=TYPE(INDEX({5;6},1))` | 64 |
| `=TYPE(INDEX({5;6},1,1))` | 1 |
| `=TYPE(INDEX(5,0,0))` | 1 |
| `=N(INDEX(5,0,0))` | `#VALUE!` |
| `=@N(INDEX(5,0,0))` | 5 |
| `=TYPE(N(INDEX(5,0,0)))` | 64 |
| `=ISERROR(N(INDEX(5,0,0)))` | `#VALUE!` |
| `=INDEX((A1:A2,B1:B2),1,1,2)` | 1 |
| `=INDEX((A1:A2,B1:B2),1,1,3)` | `#REF!` |
| `=INDEX({1,2;3,4},-1,1)` | `#VALUE!` |
| `=INDEX({1,2;3,4},1-2^-23,1)` | 1 |
| `=INDEX({1,2;3,4},1-2^-21,1)` | `{1;3}` |
| `=INDEX({1,2;3,4},1E+300,1)` | `#REF!` |

Repeat the zero and omitted selectors with `0+0`, `FALSE`, `""`, a blank reference and `1/0`. These distinguish the normalized selector from the expression that supplied it.

Sources — `K:794,807–814,3906`, `C/lookup.rs:1953–2059`, `R:773–789,2441–2452,5301–5312`.

### D. Closure binding, arity and recursion

| Formula | Prediction |
|---|---|
| `=LET(x,2,y,x+3,y*x)` | 10 |
| `=LET(x,2,f,LAMBDA(y,x+y),LET(x,9,f(3)))` | 5 |
| `=LET(x,,ISOMITTED(x))` | TRUE |
| `=LET(x,,ISBLANK(x))` | TRUE |
| `=LAMBDA([x],ISOMITTED(x))()` | TRUE |
| `=LAMBDA([x],ISOMITTED(x))(0)` | FALSE |
| `=LAMBDA(x,x)` | `#CALC!` at publication |
| `=TYPE(LAMBDA(x,x))` | 128 |
| `=LAMBDA(x,x)(1,2)` | `#VALUE!` |
| `=LET(f,ABS,TYPE(f(1,2)))` | 128 |
| `=REDUCE(,{2;3;4},LAMBDA(a,v,a*10+v))` | 234 |
| `=REDUCE(0,{1,2;3,4},LAMBDA(a,v,a*10+v))` | 1234 |
| `=REDUCE(#N/A,{1;2},LAMBDA(a,v,v))` | 2 ? |
| `=MAP({1,2;3,4},{10;20},LAMBDA(x,y,x+y))` | `{11,#N/A;23,#N/A}` |

Recheck the existing bounded recursion edge with the same expression at 4093, 4094 and 4095. The short body should be used alone.

```excel
=LET(f,LAMBDA(g,n,IF(n<=0,0,1+g(g,n-1))),f(f,4094))
```

Predictions — 4093, 4094 and `#NUM!` respectively. At 4095, IFERROR wrapped around the computation should still give `#NUM!`.

These are existing measured boundaries. Avoid unbounded recursion or repeated branching recursion. `R:203–226,247–263`, `crates/calc-fml/tests/acceptance/l1.rs:1886–1914`.

### E. Grouping, filters, ordering and totals

Use A1 `=NA()`, A2 `5`, A3 `a`, A4 `=1/0`, B1 `1`, B2 `2`, B3 `3`, B4 `4`.

| Formula | Prediction |
|---|---|
| `=GROUPBY(A1,1,SUM,0,0)` | `#VALUE!` |
| `=GROUPBY(A2,A1,SUM,0,0)` | `#N/A` |
| `=GROUPBY({#N/A},{1},SUM,0,0)` | `#VALUE!` ? |
| `=GROUPBY(VSTACK(A1),1,SUM,0,0)` | `#VALUE!` ? |
| `=GROUPBY(A3:A4,B3:B4,SUM,3,0)` | `#VALUE!` |
| `=GROUPBY(A2:A3,B2:B3,SUM,7,0,,A1)` | `#N/A` |
| `=GROUPBY(A2:A3,B2:B4,SUM,0,0,,A1)` | `#N/A` |
| `=GROUPBY(A2:A3,B2:B3,SUM,0,0,0,A1)` | `#N/A` |
| `=GROUPBY(A2:A3,B2:B3,SUM,0,0,,A1,2)` | `#N/A` |
| `=GROUPBY({1;2},{3;4},SUM,0,0,,{TRUE,FALSE})` | `#VALUE!` |
| `=GROUPBY({1;2},{3;4},SUM,0,0,,{#N/A,TRUE})` | `#N/A` ? |
| `=PIVOTBY({1;2},{3;4},{5;6},SUM,0,0,,0,,{#N/A,TRUE})` | `#VALUE!` |
| `=PIVOTBY(A1,A2,1,SUM,0,0)` | `#VALUE!` |
| `=PIVOTBY(A2,A1,1,SUM,0,0)` | `#VALUE!` |
| `=PIVOTBY({1;2},{1;2},{1,2;3,4},HSTACK(SUM,MAX,MIN),0,1,,,,A1)` | `#N/A` |
| `=GROUPBY({"A";"a";"B"},{1;2;3},SUM,0,0)` | `{"A",3;"B",3}` |
| `=GROUPBY(VSTACK(1,1+2^-52),{2;3},SUM,0,0)` | Two distinct groups |
| `=GROUPBY({1;2},{3;4},SUM,0,2)` | `#VALUE!` |
| `=GROUPBY({1;2},{3;4},SUM,0,-1)` | Total first, then groups |

For the sorting discriminator, choose a first displayed column whose order opposes the totals.

```excel
=PIVOTBY({"a";"a";"b";"b"},{"x";"y";"x";"y"},{9;1;2;20},SUM,0,0,-2,0)
```

Prediction — `a` before `b` if the first displayed column controls the sort, despite sums of 10 and 22. My tentative prediction is `a,b`.

Change the last zero to 1. Prediction — `b,a` if the displayed total controls the sort.

Repeat with AVERAGE, a two-column value array, two functions across and two functions down. Test relative modes 0 through 4 with two row and two column fields, then −1 and 5. The latter two should give `#VALUE!`.

Sources — `K:68–88,751–761,4120–4123`, `C/grouping.rs:631–667,815–854,1143–1205,1209–1251`.

### F. Array dimensions and placement

| Formula | Prediction |
|---|---|
| `=EXPAND({1,2},1,1)` | `#VALUE!` |
| `=EXPAND({1,2},,3,0)` | `{1,2,0}` |
| `=EXPAND({1},2,2,#N/A)` | `{1,#N/A;#N/A,#N/A}` |
| `=EXPAND({1},2,2,{"p"})` | `#VALUE!` |
| `=EXPAND({1},1,1,{"p"})` | `#VALUE!` |
| `=EXPAND({1},0,1)` | `#VALUE!` |
| `=EXPAND({1},1048577,1)` | `#NUM!` |
| `=EXPAND({1},2^31,1)` | `#VALUE!` |
| `=COLUMNS(EXPAND(1,1,16385,0))` | 16385 |
| `=WRAPROWS({1,2,3},2,0)` | `{1,2;3,0}` |
| `=WRAPCOLS({1,2,3},2,0)` | `{1,3;2,0}` |
| `=WRAPROWS({1,2,3},1.999999999,0)` | `{1;2;3}` |
| `=WRAPCOLS({1,2,3},4,0)` | `{1;2;3}` |
| `=WRAPROWS({1,2;3,4},0)` | `#VALUE!` |
| `=WRAPROWS({1,2},0)` | `#NUM!` |
| `=WRAPROWS({1,2},2147483647)` | `{1,2}` |
| `=WRAPROWS({1,2},2147483648)` | `#NUM!` ? |
| `=WRAPCOLS({1,2},1E+300)` | `#NUM!` ? |
| `=WRAPROWS(#N/A,0)` | `#N/A` |
| `=MUNIT(0)` | `#VALUE!` |
| `=MUNIT(1-2^-52)` | `#VALUE!` ? |
| `=MUNIT(1)` | One-cell identity |
| `=ROWS(MUNIT(2-2^-52))` | 1 |
| `=ROWS(MUNIT(2))` | 2 |
| `=MUNIT({0,2})` | `{#VALUE!,1}` |
| `=MUNIT("2.9")` | 2×2 identity |
| `=MUNIT(FALSE)` | `#VALUE!` |

Do not ask Excel to construct the held `MUNIT(1048576)` case at `K:4737`. The product source itself describes calculations that cannot complete at such sizes. `C/math.rs:475–489`.

For full-column EXPAND cases, use the existing recorded evidence at `K:268–269,273`. The repair can be tested locally with a reader that fails on any attempted materialization after a decisive shape check.

### G. RANDARRAY

The following questions have deterministic answers or testable support.

| Formula | Prediction |
|---|---|
| `=ROWS(RANDARRAY(1-2^-53))` | 1 |
| `=ROWS(RANDARRAY(1-2^-23))` | 1 |
| `=ROWS(RANDARRAY(1-2^-21))` | `#CALC!` |
| `=RANDARRAY(0)` | `#CALC!` |
| `=RANDARRAY(-1)` | `#VALUE!` |
| `=RANDARRAY(1048577,1)` | `#VALUE!` |
| `=COLUMNS(RANDARRAY(1,16384,7,7))` | 16384 |
| `=COLUMNS(RANDARRAY(1,16385,7,7))` | 16385 |
| `=INDEX(RANDARRAY(1,16385,7,7),1,16385)` | 7 |
| `=RANDARRAY(1,16385,7,7)` | `#SPILL!` on the sheet |
| `=RANDARRAY(1,1,2,1)` | `#VALUE!` |
| `=RANDARRAY(1,1,1+2^-52,2,TRUE)` | `#VALUE!` |
| `=RANDARRAY(1,1,5,5,TRUE)` | 5 |
| `=RANDARRAY(1,1,-5,-5,FALSE)` | −5 |
| `=RANDARRAY(2,2,0,2,TRUE)` | Four integral cells in `{0,1,2}` |
| `=RANDARRAY(4,1,0,2^-1000)` | Four nonnegative values no greater than `2^-1000` |
| `=RANDARRAY(4,1,-1E+308,1E+308)` | Four finite in-range values ? |
| `=RANDARRAY(8,1,2^53,2^53+2,TRUE)` | Only representable integral values in the interval ? |
| `=RANDARRAY(8,1,0,2^54,TRUE)` | Integral in-range values, no assertion of individual draw equality |

For the existing exceptional-bound layout, set E1 to `=ROUND((2-2^-52)*2^1023,-308)` and E2 to `=-E1`. This comes from `X/functions-OVERFLOW-WHOLE-FRESH.json:1`.

| Formula | Predicted support under the current hypothesis |
|---|---|
| `=RANDARRAY(16,1,-5,E1,TRUE)` | −5 through −1 |
| `=RANDARRAY(16,1,0,E1,TRUE)` | All zero |
| `=RANDARRAY(16,1,1,E1,TRUE)` | −2 through 1 |
| `=RANDARRAY(16,1,3,E1,TRUE)` | −4 through 3 |
| `=RANDARRAY(16,1,4,E1,TRUE)` | −8 through 7 |
| `=RANDARRAY(16,1,5,E2,TRUE)` | −8 through 7 |
| `=RANDARRAY(4,1,E1,1,TRUE)` | `#VALUE!` |
| `=RANDARRAY(16,1,0.5,E1,FALSE)` | Lower endpoint around `2^1023` |
| `=RANDARRAY(16,1,2-2^-52,E1,FALSE)` | Signed wide support ? |
| `=RANDARRAY(16,1,2,E1,FALSE)` | Positive support beginning at 2 ? |
| `=RANDARRAY(16,1,2+2^-51,E1,FALSE)` | Same regime as 2 ? |

Collect short independent batches. Repeat around integer lower endpoints 7, 8, 9 and 15, 16, 17. Absence of a rare endpoint in a small sample is inconclusive.

Sources — `C/random.rs:67–124`, `T/f1_stats.rs:7800–7895`, `X/functions-RANDARRAY-NEAR-WHOLE.json:2–5`.

### H. MDETERM, N and FREQUENCY

Use a separate sheet with these computed cells.

```excel
A1 = POWER(2,-1022)
A2 = 1.5*A1-A1
A3 = A1-1.5*A1
A4 = (1+2^-52)*A1-A1
A5 = A1-(1+2^-52)*A1
A6 = (1+2^-4)*A1-A1
A7 = (1+2^-5)*A1-A1
A8 = EXP(-745)
```

Record each producer's actual bits before using it.

| Formula | Prediction |
|---|---|
| `=A4*2^1022` | `2^-52` |
| `=N(A4)*2^1022` | `#NUM!` from the sweep |
| `=N(A5)*2^1022` | `#NUM!` from the sweep |
| `=N(A6)*2^1022` | `#NUM!` from the sweep |
| `=N(A7)*2^1022` | `#NUM!` from the sweep |
| `=N(A1)*2^1022` | 1 |
| `=N(EXP(-745))*2^1022` | `2^-52` ? |
| `=N(A8)*2^1022` | `#NUM!` ? |
| `=N(A4+0)*2^1022` | `2^-52` ? |
| `=N(INDEX(A4:A5,1))*2^1022` | `#NUM!` ? |
| `=N(VSTACK(A4))*2^1022` | `2^-52` ? |
| `=ISERROR(N(A4))` | TRUE ? |
| `=TYPE(N(A4))` | 16 ? |
| `=N({TRUE,FALSE,"3",#N/A})` | `{1,0,0,#N/A}` |
| `=N(LAMBDA(x,x))` | `#VALUE!` |
| `=MDETERM(A2)*2^1022` | 0.5 |
| `=MDETERM(VSTACK(HSTACK(A2,0),HSTACK(0,1)))` | Positive zero |
| `=MDETERM(VSTACK(HSTACK(2,A1),HSTACK(2,1.5*A1)))` | Exactly `2^-1022` |
| `=MDETERM({0,1;1,0})` | −1 |
| `=MDETERM({1,2;2,4})` | Positive zero |
| `=MDETERM({1,2,3;4,5,6})` | `#VALUE!` |
| `=MDETERM({1,TRUE;2,3})` | `#VALUE!` |
| `=MDETERM({1,#N/A;2,3})` | `#N/A` |
| `=MDETERM({1,1.5E+308;1,-1.5E+308})` | `#NUM!` |
| `=MDETERM({1E+200,0,0;0,1E+200,0;0,0,0})` | `#NUM!` before reaching the zero pivot |

For the exceptional singleton, compare `=MDETERM(E1)`, `=MDETERM(+E1)`, `=MDETERM(-E1)`, `=MDETERM(VSTACK(E1))`, `=MDETERM(VSTACK(N(E1)))` and `=MDETERM(VSTACK(IF(TRUE,E1)))`.

My tentative predictions in order are the stored number, stored number, `#NUM!`, stored number, `#NUM!`, `#NUM!`. The last two are explicitly in conflict with the general clear-status interpretation. Run each on a fresh calculation and after a known status-clearing operation.

Sources — `K:3989–4031`, `T/acceptance.rs:2217–2261`, `P/matrix_family.rs:86–106`, `X/functions-stats-r13-ov1.json:1–16`.

For FREQUENCY set B1:B4 to 1,2,3,4.

| Formula | Prediction |
|---|---|
| `=FREQUENCY(B1:B4,{3;1;3})` | `{2;1;0;1}` |
| `=FREQUENCY(B1:B4,{3;3;1})` | `{2;0;1;1}` |
| `=FREQUENCY(,{3;1;3})` | `#VALUE!` |
| `=FREQUENCY(B1:B4,)` | `#VALUE!` ? |
| `=FREQUENCY(B1:B4,OFFSET(B1,{0;1},0))` | `#VALUE!` |
| `=FREQUENCY(OFFSET(B1,{0;1},0),{1;2})` | `{1;1;0}` ? |
| `=FREQUENCY(B1:B4,{2;#DIV/0!})` | `{2;2}` |
| `=FREQUENCY(B1:B4,1/0)` | `#DIV/0!` |
| `=FREQUENCY(B1:B4,{"x";TRUE})` | `{0;4}` |
| `=FREQUENCY({1;#N/A;2},{1;2})` | `#N/A` |
| `=FREQUENCY({1;2},LAMBDA(x,x))` | `#VALUE!` ? |
| `=FREQUENCY(VSTACK(1-2^-53,1,1+2^-52),{1})` | `{2;1}` |
| `=FREQUENCY(VSTACK(A3,A2,A4),{0})` | `{1;2}` |
| `=FREQUENCY(VSTACK(1E+300*(1+2^-52)),{1E+300})` | `{0;1}` |

Sources — `K:698–699`, `C/statistics.rs:631–671,929–984`, `C/aggregate.rs:1144–1175`.

### I. Floating-point status probes

Reuse the established probe pattern. With E1 holding the exceptional number described above, substitute each expression for `F` in this formula.

```excel
=IF(E1,1,2)*0+IFERROR((F="")*0,10)+IFERROR(ROUND(5,0)*0,1)
```

The tens digit identifies an error in F. The units digit identifies whether the raised status remains visible to ROUND.

| F | Prediction |
|---|---:|
| `RANDARRAY(1,1,5,5,TRUE)` | 1 |
| `RANDARRAY(1,1,1,0)` | 11 |
| `RANDARRAY(0)` | 11 |
| `EXPAND({1},1,"x")` | 11 |
| `EXPAND({1},1,0)` | 10 ? |
| `REDUCE(#N/A,{1},LAMBDA(a,b,a))` | 10 |
| `REDUCE(#N/A,{1},LAMBDA(a,b,7))` | 0 ? |
| `REDUCE(0,{1},LAMBDA(a,b,NA()))` | 10 ? |
| `ISERROR(#N/A)` | 0 |
| `TYPE(#N/A)` | 0 |
| `MUNIT(1)` | 0 |
| `MDETERM(1)` | 10 |
| `IFERROR(1/0,7)` | 1 ? |

The REDUCE pair tests whether the accumulator is supplied to the callback as a value even when it is an error. The EXPAND pair distinguishes failure during conversion from failure after the function starts.

Sources — `FS:180–200,222–316,369–389,565–625`, `K:272,4161–4163,4181–4182,4208`.

---

## 5. Repair order and independent landing gates

| Step | Change | Evidence required before landing |
|---|---|---|
| 1 | Add the F2 regression from `dc-ns39b` and extend the existing F1/F3 cases and retry driver | Demonstrate cold failure, reference results and complete effect transcripts. Retain the existing ignored tests until fixed. |
| 2 | Repair F1 with retained lifted operations, including lifted lazy selection | Ready and late results agree for arithmetic, comparisons, blanks, errors, multiple waits, unused elements and self-spill. Remove F1's ignore. |
| 3 | Repair F2 by retaining function-valued invocation and helper children | Direct and indirect MAP and REDUCE agree in shape, values, errors, callback occurrences and draws under both budgets. |
| 4 | Repair F3 and audit other slice-local semantic state | Preserve the scalar/element distinction, check complete spilled values, and remove F3's ignore. Verify helper element-read and occurrence numbering. |
| 5 | Preserve singleton TEXTSPLIT and regex arrays | TYPE, aggregate, MAP, EXPAND and WRAP cases pass together. Check mode 0 and direct scalar controls. |
| 6 | Centralize contained-array extraction and INDEX selection descriptions | Test positive, omitted, zero, computed and reference selectors. Include legacy and dynamic publication. |
| 7 | Repair LET, LAMBDA, IF and IFERROR interpretation transitions | Pass the mixed-consumer and returned-fallback cases without extra callback executions. |
| 8 | Repair helper cell admission and REDUCE accumulator interpretation | Accept valid scalar interpretations from held values while preserving `#CALC!` for genuine nested arrays. |
| 9 | Separate GROUPBY/PIVOTBY role validation and filter precedence | Fresh singleton, header, filter-shape, mismatched-height and invalid-control probes. |
| 10 | Repair grouping order and retain aggregation traversal | Test sort by displayed columns and totals, relative modes, callback order and status location. |
| 11 | Fix EXPAND's shape checks and RANDARRAY intermediate width | Verify valid intermediate results wider than the sheet and actual blocked placement separately. |
| 12 | Fix FREQUENCY's two input-form failures | Keep exact-double, duplicate-bin, held-error and original-order tests. |
| 13 | Resolve N, MDETERM, REDUCE, EXPAND and RANDARRAY status questions | Obtain independent Excel captures that distinguish producer, conversion, execution and publication. |
| 14 | Re-establish RANDARRAY's exceptional-bound transformation | Freeze candidate support and operation order before asking for fresh results. Check a deterministic draw stream separately from Excel's volatile samples. |

Steps 5, 9, 11 and 12 can be developed independently of the continuation repair, subject to coordination over shared evaluator files.

For each landing, use the existing application route, compare the full spill and exact numeric words, and record new failures as well as repaired cases. The engine campaign explicitly places F1–F3 after the current function-sweep ownership of `run.rs`. `docs/architecture/review-2026-12-engine/README.md:46–54`.

The numerical landing rule remains the one in `docs/research/last-bit-guide.md:18–28`. A fresh Excel holdout is required before introducing a new numeric rule.

---

## 6. Function verdicts

The special-casing column includes evaluator behavior specifically associated with a function.

| function | verdict | one-line reason | special-casing |
|---|---|---|---|
| LET | rework | Binding and return transitions lose or change array interpretations. `R:5485–5506` | clear |
| LAMBDA | rework | Dual body execution and synchronous invocation cannot reliably preserve suspended work. `R:3760–3867` | doubtful |
| MAP | rework | F2 loses a child and callback-cell admission rejects valid scalar interpretations. `R:3786`, `C/lambda_helpers.rs:188–205` | clear |
| REDUCE | rework | Accumulator exposure uses timing and read-history heuristics, with a status-order failure. `C/lambda_helpers.rs:686–712` | clear |
| INDEX | rework | Selection identity and array interpretation are decided independently in two layers. `C/lookup.rs:2039–2115`, `R:5308–5312` | clear |
| EXPAND | rework | Materializes impossible references before deciding shape and inherits lost singleton arrays. `C/arrays.rs:1245–1280` | none |
| WRAPROWS | check | Reshape is coherent. Verify lifted count and pad behavior after producer repair. `P/dynamic_array_reshape_family.rs:535–576` | none |
| WRAPCOLS | check | Shares the singleton-array defect with WRAPROWS. `P/dynamic_array_reshape_family.rs:579–600` | none |
| RANDARRAY | rework | Premature spill rejection, missing status classification and an insufficiently established exceptional-bound transformation. `C/random.rs:79–124,196–235` | clear |
| GROUPBY | rework | Role-specific error precedence, aggregate execution order and callback retention need repair. `C/grouping.rs:82–107,464–539,821–902` | doubtful |
| PIVOTBY | rework | Filter precedence, value ranking and total layout have contradictory cases. `C/grouping.rs:1127–1150,1209–1265` | doubtful |
| MDETERM | check | Preserve measured LU arithmetic and resolve conflicting singleton-status evidence. `P/matrix_family.rs:86–126` | none |
| MUNIT | leave | Straight identity construction with an explicit resource refusal. `C/math.rs:482–497` | none |
| FREQUENCY | rework | Fix omission and reference-array admission while preserving exact bin counting. `C/statistics.rs:631–671,943–955` | none |
| TYPE | rework | Correct ordinary classification, but nested boxed arrays can reach a scalar-only refusal. `C/information.rs:391–421` | doubtful |
| N | rework | Resolve subnormal reference behavior and centralize array exposure. `C/information.rs:289–338,439–469` | doubtful |
| ISERROR | check | Scalar predicate is sound. Verify suspended, lifted and boxed inputs. `C/information.rs:125–133` | none |
| IF | rework | Preserve lazy selection and the actual pending element across waits. `R:3467–3487,3729–3733` | doubtful |
| IFERROR | rework | Fallback demand, suspended selection and returned-array interpretation overlap. `R:3492–3567,3607–3617` | clear |

**Final assessment.** The three suspension faults and the singleton-array loss are the strongest immediately actionable findings. The contained-array model is the largest remaining design problem. The evidence does not justify replacing the determinant algorithm, inventing a blanket rule for N's subnormal inputs, or claiming last-bit parity for independently generated RANDARRAY draws. Those questions need the discriminating Excel captures above.