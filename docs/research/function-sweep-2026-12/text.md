# DNA Calc review — text and number reading

**Scope:** TEXT, VALUE, NUMBERVALUE, DATEVALUE, TIMEVALUE, ARRAYTOTEXT, UNICODE, TEXTSPLIT, TEXTJOIN, LEN, LEFT, RIGHTB, FIND, REPT, DOLLAR and USDOLLAR.

**Revision reviewed:** `9b01dcf2f`. Read-only review. I made no changes, ran no builds or tests, and asked no new questions of Excel. Predictions below are proposals for the repair agent to verify.

## 1. Findings at a glance

The most important finding is that **169 of the 285 listed discrepancies have a documented explanation in the environment used to judge them**. The current witness harness already contains the corresponding correction. Rejudge those rows before changing any worksheet kernel.

The strongest remaining defect is `TEXTSPLIT` discarding the array type of a one-cell result. It affects considerably more functions than the six discrepancies filed against `TEXTSPLIT`.

The most difficult remaining issue is `TEXT` formatting a thirteenth month through a calendar that lacks a thirteenth month name. Identical formulas have produced different letters in recorded Excel runs. A table of answers would be particularly misleading here.

| Cause | Listed rows | Confidence | Owner of repair |
|---|---:|---|---|
| Incorrect recorded thousands separator | 133 | High | Witness replay |
| Missing culture or calculation date for date-like text | 32 | High | Witness replay |
| Missing compatibility version or currency profile | 4 | High | Witness replay |
| Calendar month 13, five-letter month token | 69 | Certain refusal site, uncertain Excel rule | TEXT calendar names |
| Scientific formatting of the overflow number | 17 | Certain disagreement, conflicting evidence | TEXT formatter |
| Grouping, pivot sorting, aggregation order or spill evaluation | 21 | High that the serializer is downstream | GROUPBY, PIVOTBY, evaluator |
| One-cell array collapsed to text | 4 | Certain | TEXTSPLIT |
| Oversize split text | 1 | High | TEXTSPLIT or array construction |
| Unread UTF-16 result | 1 | Certain observation problem | Capture and comparison |
| WRAPROWS refusal inside TEXTJOIN | 1 | High | WRAPROWS or its call context |
| Exceptional count reaching REPT and RIGHTB | 2 | Conflicting evidence | Establish what reaches the kernel |
| **Total** | **285** | | |

These are counts of historical discrepancy records, **not a measurement of the current build**. The DOLLAR entry in `LIST.md` refers to the two USDOLLAR rows and should not be counted twice.

Sources: `~/codex-runs/sweep280/LIST.md:15,19,25–37,543–556,565`; `~/codex-runs/sweep280/known.md:67–88,3908–3910,4049–4117,4210–4214,4244–4423,4460–4479`.

### Citation key

The following abbreviations keep the source references readable. All source paths are relative to `crates/calc-func/src/` unless otherwise indicated.

| Key | File |
|---|---|
| TF | `catalogue/text_format.rs` |
| T | `catalogue/text_functions.rs` |
| TK | `ported/text_kernels.rs` |
| TM | `ported/text_more.rs` |
| V | `value_text.rs` |
| F | `format/mod.rs` |
| C | `format/code.rs` |
| D | `format/datetime.rs` |
| N | `format/names.rs` |
| CAL | `format/calendars.rs` |
| Q | `number_text.rs` |
| G | `catalogue/grouping.rs` |
| FT | `crates/calc-func/tests/f2_text.rs` |
| DT | `crates/calc-func/tests/f2_dates.rs` |
| K | `~/codex-runs/sweep280/known.md` |
| E | `migration/evidence/dc-gev3i-sweep-environments.json` |
| GT | `migration/evidence/dc-gev3i-gt2-sheet-cases.json` |
| W | `tools/xtask-harness/src/witness.rs` |

I have excluded the shared argument-reading work described in `~/codex-runs/argread1/report.md:335–343,719`, except for decisions made inside these kernels.

---

## 2. Current implementation and suspected fitting

### TEXT

**Current computation.** Checks argument errors, format type and the 255-UTF-16-unit format limit. It distinguishes numeric input, numeric text, other text and logical input. It then compiles the format, selects a section and dispatches to general, numeric, scientific, fraction, date or text formatting. Formatted output also has a 255-unit limit. There are separate entry paths for missing settings and the exceptional overflow number.

Sources: TF:105–262, F:2536–2590,2674–2823,2827–2854,2933–3145, C:364–405.

**Clear special-casing**

- `mixed_fraction_under_space_grouping` recognizes a small language of raw strings by splitting at the last space. It accepts particular placeholder alphabets and fixed denominators of at most nine characters. The associated comment enumerates the examples that motivated it. This duplicates the format grammar and misses equivalent escaped, quoted, decorated or differently tokenized formats. F:2252–2274.
- The overflow scientific path rejects every mantissa with more than one integer placeholder. Later recorded answers directly contradict it. F:2812–2821, K:4275–4289.
- The same path bypasses the normalization used by ordinary numeric sections, including comma resolution and insertion of an implicit integer placeholder. F:2792–2821 versus F:3028–3041.

**Doubtful special-casing and generalization risks**

- Several independent recognizers decide whether a section is numeric. In particular, literal scientific notation, the repair of `E+` classified as a calendar era, and the automatic minus sign of a literal-digit format have separate rules. F:117–204,2969–2977,3032–3040,3066–3085.
- The fraction denominator parser finds the last digit-and-point field, accumulates literal digits using powers limited to four decimal places, then wraps the result through a signed 16-bit representation. The representation is plausible. I see insufficient evidence for the four-place saturation. F:1769–1825.
- Fraction formatting has additional rules for deferred placeholder runs and shifting percentages and commas. These deserve generated token combinations rather than more examples added to the recognizers. F:1995–2074,2103–2113.
- The formatter tries three separator profiles when neither separator is known. Agreement among those three does not establish independence from all possible Excel separators. This is a fallback policy, not an Excel formatting algorithm. F:2536–2549,2570–2590.
- Raw input is converted with `to_string_lossy()` on several paths. An unmatched surrogate in a quoted literal or text section can therefore become U+FFFD. TF:146,182,210.
- Format token limits, repeated tags, the special treatment of tags inherited from the first section, and the distinction between ordinary and localized decimal tokens should be tested together. C:364–405,556–602,669–670,841.

**Calendar tables need a distinction.** The following are measured data or plausible representations of Excel data. Their existence alone is not evidence of fitting individual formulas.

- Locale month and weekday data, packed calendar name lists, Hijri lists and Windows month forms. See `format/tagged_names.rs:1–8`, `format/tagged_calendar_names.rs:1–5`, `format/tagged_hijri_names.rs:1–5`, `format/windows_months.rs:1–6`.
- Hebrew calendar repetition after Gregorian 2238, the 654-year period, and the separate Hebrew name limits at 8263 and multiples of 1000. The comments document wide year sweeps. CAL:47–62,88–105,135–153.
- Lunar-calendar mapping and date tables. CAL:277–287,391,494–531, `format/um_al_qura.rs:1–9`.
- The 32 Saka LCIDs using Devanagari and exceptions `0x0014`, `0xF814`, `0x0CEB` are conspicuous, but the source reports testing all 579 named tags. Keep them as measured locale data pending independent checks. D:1040–1066.
- Language offsets and selection of host names versus calendar-specific names need independent validation, especially unknown and neutral LCIDs. N:83–135,229–289, D:484–518,603–650.

The numerical core warrants preservation. See section 4.

### VALUE

**Current computation.** Returns numeric inputs directly, including representable subnormals. Blank is zero, logical is `#VALUE!`. Tries a plain decimal fast path, then the common numeric/date/time grammar. Reading is terminated at the first NUL. Numeric text is processed before date and time text.

Sources: TF:26–92, `kernel.rs:133–145`, `coerce.rs:78–90`, V:58,172–290.

**Doubtful conditions**

- `measured_host_reader` names specific locale IDs, decimal `"."`, three group separators and currency `"R"`. V:133–141.
- The positive and negative Unicode-space lists, 17 accepted decimal-digit sets, and separate Ethiopic handling are a measured character classification. They are genuine evidence, but the gate combines host identity with character recognition. V:143–168,193–237,245–268.
- Ethiopic conversion stops before the exponent or mixed-fraction component. Date-field digit handling follows a different path. V:245–265,606–634.
- Host-specific euro suffix acceptance, Rand prefix behavior, and currency-plus-percent rejection have separate branches. V:296–359,440–476.
- Leading zero groups and the competition between a space-grouped integer and a mixed fraction depend on the whole part being nonzero and on a three-digit run. V:372–395,524–557.

These are candidates for a profile-driven scanner with a consistent digit classification and explicit grammatical states. Do not replace the existing decimal conversion merely because the surrounding grammar has become complicated.

### NUMBERVALUE

**Current computation.** Converts the input to text, resolves the first UTF-16 unit of each separator, obtains omitted separators from the environment, removes four ASCII whitespace characters, removes grouping before the explicit decimal, translates the decimal to the host separator, strips trailing percent signs, calls the VALUE grammar and divides successively by 100.

Sources: TF:740–899, TM:14–33.

**Doubtful conditions**

- The default group converts U+00A0 to ASCII space, and a supplied decimal equal to that group moves grouping to the host decimal. This looks unusual but is supported by explicit comparisons. TF:802–818.
- Unicode format-character rejection is a manually enumerated classification. TF:831–869,901–918.
- With explicit separators but missing host context, the separate coercion fallback can diverge from the full grammar. TF:882–897.
- Numeric inputs are first written and then their point is replaced by the host decimal. This should use the same localized number-writing operation everywhere that requires it. TF:749–765.

The 68 listed rows do not establish a defect in this normalization algorithm. Their provenance is discussed below.

### DATEVALUE and TIMEVALUE

**Current computation.** Both call the shared VALUE text grammar and require a `DateTime` reading. DATEVALUE floors the stored serial. TIMEVALUE subtracts that floor from the stored serial. Neither accepts a plain numeric reading as a date/time string.

Sources: `catalogue/dates.rs:390–403`, V:560–575,689–831,834–1020.

**Doubtful conditions shared by both**

- Nine fields, special blank and missing-field representations, and numeric encodings of month names and AM/PM markers. V:560–575,606–679.
- A small grammar of clock joins, including `:.`, `:.:` and marker-followed-by-more-fields. One out-of-range component is permitted without an AM/PM marker. V:689–751.
- Fractional seconds use a floating power of ten, half-up rounding, saturation to an unsigned word and reinterpretation as a signed short. V:755–760.
- English month names accept any prefix of at least three letters. The two-digit year boundary is hardcoded at 30. Compare V:834–867 with the available profile information in `locale.rs:399`.
- Yearless date feasibility uses 2024 when no clock exists. This is a leap-year feasibility test. The actual year is still required to produce a year-dependent answer. V:933–950.
- 1904-system handling refuses a particular blank-plus-clock combination. V:1002–1015.

The date parser is much more mature than the earlier readings suggest. Its source reports a substantial independent holdout, V:562–564. I would retain the grammar and test the doubtful boundaries individually.

### ARRAYTOTEXT

**Current computation.** Reads the input grid in row-major order. Concise mode joins with comma-space. Strict mode emits braces, comma-separated columns, semicolon-separated rows, and quoted text with doubled quotes. It distinguishes scalar errors from errors contained in arrays. It returns `#CALC!` beyond 32,767 UTF-16 units.

Sources: TF:338–364,599–737, TM:223–239, `coerce.rs:275–293`, Q:476–500.

**Doubtful conditions**

- Hardcoded punctuation in both formats should be checked under a decimal-comma host. TF:715–720.
- Reference-array detection precedes ordinary format validation, and a one-cell reference has special blank/error treatment. These are documented observations, not obvious fitted answers. TF:659–708.
- Number writing has dedicated width and exponent thresholds. Preserve the existing distinction between general cell formatting and number-to-text coercion until independently measured. Q:476–500.

I found no serializer condition that explains the ordering and missing `#NUM!` values in K:68–88.

### UNICODE

**Current computation.** Limits the input to 255 UTF-16 units. Empty text and an unmatched initial high surrogate give `#VALUE!`. A valid pair is decoded. A low surrogate on its own returns its numeric code unit.

Sources: T:45–58,493–496, TK:447–464.

**Special-casing:** None apparent. The asymmetry between high and low surrogates is explicitly measured. The 15 listed discrepancies originate in TEXT before UNICODE receives anything.

### TEXTSPLIT

**Current computation.** Reads delimiter sets and flags, validates the padding value, scans UTF-16 units left to right, and tries column delimiters before row delimiters. Within a set it takes the longest match. It optionally folds case, suppresses empty pieces and rows, then constructs a padded rectangular array.

Sources: TF:503–596, TM:37–74,162–219, TK:479–494,528–560.

**Clear special-casing**

- A result with height and width both equal to one is explicitly returned as scalar text. TF:554–556. The next ten lines already contain the correct general array-construction mechanism.
- This contradicts the padding rule immediately below it, which correctly rejects even a one-element array. TF:568–596.

**Other risks**

- No limit is checked on a piece before it becomes an array cell. TM:196–216, TF:539–565.
- The array construction limit is an engine resource restriction, explicitly represented as a refusal. Keep it separate from Excel's worksheet limits. TF:545–552, `catalogue/kit.rs:505`.
- Case folding depends on the existing measured casing tables. Check supplementary characters and multi-unit case mappings. Do not replace this with unrestricted Unicode case folding without evidence.

### TEXTJOIN

**Current computation.** Reads delimiters as a cyclic sequence, retains sparse positions, visits values and blanks in row-major order, and checks available room for the next delimiter before converting or ignoring the next value. The result limit is 32,767 UTF-16 units.

Sources: T:355–474.

**Special-casing:** None apparent. The check before skipping an empty value is unusual but directly supported by recorded experiments. T:415–420. The sole discrepancy is a refusal in the nested WRAPROWS call.

### LEN

**Current computation.** Compatibility version 1 counts UTF-16 units. Version 2 counts a valid pair once and excludes an unmatched final high surrogate. It accepts computed text longer than a worksheet cell.

Sources: T:35–52,497–505, TK:100–113.

**Special-casing:** None apparent. The fallback to version 1 when no environment exists is relevant to replay. T:35–43.

### LEFT

**Current computation.** Reads a nonnegative count using the shared tolerant integer operation. It advances over valid pairs as characters. If a terminal high surrogate prevents the scan from satisfying the requested character count, it falls back to the requested number of raw units. The returned piece is limited to 32,767 units.

Sources: T:88–130, TK:24–53,70–131.

**Doubtful condition:** `left_units` can return fewer units when the requested count increases. The comment documents real examples with two emoji followed by an unmatched high surrogate. TK:115–125. Verify this as a general scan failure rule across both compatibility versions. LEFT does not consult `count_surrogate_pairs`, unlike LEN and FIND. T:126–130,497–506.

The recorded catalogue section is worth preserving as a control: `crates/calc-func/tests/captures/catalogue/sections/dcfl2_text.capture.json:15,78,94,157,173`.

### RIGHTB

**Current computation.** Refuses Japanese, Korean and Chinese double-byte profiles, then follows the ordinary RIGHT path. The suffix is selected by decoded-character count, with the common piece limit. Its exceptional-count branch returns empty text.

Sources: T:75–109,132–137,509–516, TK:96–98,133–136.

**Doubtful conditions:** The exceptional-count behavior requires reconciliation with K:4214. The three-profile refusal also leaves the full byte-function domain unimplemented. Other single-byte profiles and compatibility versions need paired character/byte controls.

### FIND

**Current computation.** Validates a one-based tolerant start. Version 1 searches units. Version 2 scans character boundaries, excludes a final unmatched high surrogate from both operands and rejects a match ending inside a pair. An empty needle is allowed through length plus one.

Sources: T:160–180, TK:253–297.

**Special-casing:** None apparent. The unanswered long-text question depends on whether a nested concatenation truncates before FIND receives it. `catalogue/text.rs:34–39,63–70`, K:5009.

### REPT

**Current computation.** Checks the count's sign and signed-32-bit range before truncation. Rejects an input longer than 255 UTF-16 units even when the count truncates to zero. Empty input returns immediately. Rejects output beyond 32,767 units.

Sources: T:528–534, TK:389–423.

**Special-casing:** None apparent in the ordinary kernel. The 255-unit input limit is backed by varied direct controls including computed strings. The discrepancy at K:4211 concerns the exceptional count.

### DOLLAR and USDOLLAR

**Current computation.** Both names call the same function. It reads the magnitude of places through the tolerant integer operation, restores the sign, rounds through the common fixed formatter, applies grouping and the locale's currency placement and negative pattern. Omitted places default to two. An explicit empty slot means zero.

Sources: TF:264–285,310–335,1837,1863–1865, F:292–375, `locale.rs:494–548`.

**Doubtful conditions**

- Places above 127 are rejected. Places below −400 are clamped to −400. The latter is a computational bound for rounding to zero and is supported by extreme examples. TF:271–285.
- For extremely negative places and a negative input, the kernel reconstructs the 15-digit decimal, reads it back, clamps the integer position at `-i32::MAX`, then tests whether adding the decimal position overflows. TF:315–332.
- The logic for retaining a minus on zero is distributed between this reconstruction and the currency renderer. F:339–357.

This looks like an attempt to reproduce a signed-position calculation. It deserves a more general expression backed by fresh neighboring values. Existing evidence already rules out a simple magnitude cutoff. FT:2935–2958.

USDOLLAR is correctly registered as a locale-sensitive alias in this checkout. FT:2921–2933.

---

## 3. Known wrong answers grouped by cause

### A. Replay used different settings from the answering Excel process — 169 rows

**Confidence: high. Rejudge first.**

#### A1. TEXT with literal-digit comma formats — 97

K:4316–4412 all use `"12,2"`. Excel generally returns `"122"` and the old evaluation returns `"12,2"`.

The sweep recorded the predicted thousands separator U+00A0. Its actual Excel environment had decimal point and comma grouping. I checked the listed bank source paths against the environment mapping. These TEXT rows map to `00851215b6f4`.

E:3–8,35–45,1493–1496.

Current formatting already recognizes literal digits on either side of a grouping token. F:772–824,2859–2865,3028–3044. FT:460–481 tests the same number and format under both grouping settings.

**Rule:** The interpretation of the comma comes from the active format-code separator. Preserve literal punctuation under the space-grouping host.

**Repair:** Replay with the recorded answering environment. No formula-specific change.

#### A2. NUMBERVALUE defaults — 36

K:4050–4055,4086–4109,4111–4116.

Of these, 32 map to `00851215b6f4` and four to `08b9a38a9bc7`. Both used decimal point and comma grouping. E:35–45,57–67,1120–1255.

Examples:

| Formula | Recorded Excel | Explanation |
|---|---:|---|
| `=NUMBERVALUE("+12.34",",")` | 1234 | Explicit decimal takes the default group's role, so grouping moves to `"."` |
| `=NUMBERVALUE("3,0")` | 30 | Comma removed as grouping |
| `=NUMBERVALUE("1e3,0","%")` | `1E30` | Group removal happens before the exponent is parsed |
| `=NUMBERVALUE("3.5%%",",")` | 0.0035 | Read 35, then divide by 100 twice |
| `=NUMBERVALUE(",","123")` | 0 | Only a removable group remains |

Recorded bits for the exponential example are `46293e5939a08cea`. K:4086–4088. The implementation already has the necessary operations. TF:795–824,849–898.

#### A3. NUMBERVALUE reaches the date reader — 32

K:4056–4085,4110,4117.

A simple example is `NUMBERVALUE("1/3"," ")`. Another is `NUMBERVALUE("1e-3","Hello World","e")`, which turns into `"1-3"` after group removal.

The recorded answers are 2026 date serials. `"1/3"` gives 46025, bits `40e6792000000000`. `"2/24"` gives 46077, bits `40e67fa000000000`. E:8, K:4057–4061,4083–4085,4110.

The common reader requires the short-date order and calculation year. V:903–950. The missing-context fallback cannot generally provide either. TF:882–897.

**Rule:** NUMBERVALUE normalizes text and then uses the ordinary reader, including its date grammar.

**Repair:** Supply the authenticated culture, date system and calculation date. Do not teach NUMBERVALUE that specific slash strings are dates.

#### A4. LEN and USDOLLAR — four

K:3909–3910,4478–4479.

The gt2 evidence establishes compatibility version 2 and the en-ZA host settings. GT:3–16. LEN's discrepancy is exactly one character versus two UTF-16 units per emoji. USDOLLAR requires a profile and the old bank reported a refusal.

The current tests explicitly expect `"R1.00"` and `"-R1 234.6"`. FT:2921–2933. See also FT:2198–2202,2960–3005.

**Existing repair to use:** W:2159–2215 loads both evidence files and supplies the missing settings. W:2340–2343 applies it to ordinary and spill rows. W:7087–7115 contains executable controls for the TEXT and LEN cases.

Do not replace the capture's environment with a generic en-ZA profile. Its default settings can differ from the answering process's overrides. `locale.rs:659–678`, W:669–672.

### B. TEXT cannot name the host's thirteenth month — 69 rows

**Confidence: certain cause of refusal. Excel's general return value remains unsettled.**

K:4246–4274,4291–4315 account for 54 TEXT records. K:4461–4475 contributes 15 UNICODE records.

D:603–611 treats a month width of exactly five as a request for the letter form. N:119–122 explicitly handles month 13 without a letter as empty and refuses the letter request.

The decisive evidence is the same formula:

```excel
=UNICODE(TEXT(45553,"[$-80000]mmmmm"))
```

| Recorded source | Result |
|---|---:|
| K:4461 | 105, `i` |
| K:4472 | 109, `m` |
| K:4475 | 101, `e`, bits `4059400000000000` |

Other records contain U+0000 in that position. K:4309,4312–4315. The stable observations are month number 13, short and long names of length zero, and a five-letter-token result of length one. K:4273–4274,4296.

**Likely rule:** Numeric calendar conversion and month-name lookup are separate operations. The host fallback list has twelve names, and the one-letter operation is behaving differently from a substring of an empty name.

**Smallest design:** Keep the distinction between a calendar-specific name list, a twelve-name host list, and the host list without a thirteenth name. Represent the unresolved one-letter result explicitly. Do not substitute December, `"i"`, `"m"`, `"e"` or NUL globally.

If successive public-interface observations cannot establish a deterministic input-dependent value, keep the typed refusal and document the reproducible limits. There is no basis for a UNICODE change.

### C. Scientific formatting of the exceptional number — 17 rows

**Confidence: certain defects in the current branch. Uncertain which Excel condition distinguishes the conflicting runs.**

- K:4245 has `[Red]0.0E+0` returning `#NUM!` where DNA returns zero text.
- K:4275–4289 have 15 multi-place scientific formats returning zero text where DNA returns `#NUM!`.
- K:4290 has `.0E+0` versus `..0E+0`.

F:2812–2821 encodes the opposite conclusion from an earlier experiment. Its own comment records `[Red]0.0E+0` as zero text and `##0.0E+0` as `#NUM!`.

The doubled decimal is independently explainable. F:849–853,938–941 puts the point preceding the first digit into the literal prefix. F:1006–1013 renders it. F:1356–1359 renders the scientific decimal again.

**Likely rule:** Once Excel has elected to write the exceptional value through a zero scientific representation, it uses the mantissa slots, grouping, literal characters and exponent sign of the selected section. The later sweep supports that interpretation across widths and both signs. Whether Excel always elects that representation is unresolved.

**Smallest design:** Build a normalized scientific layout once. Identify prefix, explicit integer slots, decimal, fractional slots, exponent and suffix before rendering. Keep an explicit zero-width integer part. Pass a zero significand and exponent to that layout when the exceptional-value behavior is established. Remove the independent width-based refusal only after the conflicting controls are repeated.

### D. ARRAYTOTEXT is showing different upstream arrays — 21 rows

**Confidence: high for upstream ownership. Medium or lower for the precise ordering rule.**

K:68–76 combines a preceding exceptional calculation with GROUPBY or PIVOTBY. K:77–85 serializes existing spills. K:86–88 shows different row orders even without that preceding expression.

Three issues need separate experiments.

1. **Sorting where a total is hidden.** G:1209–1251 computes aggregates for value-based sorting, including row totals that may never be displayed. The three ordinary cases disagree on ordering for SUM, AVERAGE and STDEV.S. Possibilities include ranking by a visible column, retaining field order when a total is absent, or a different total aggregation.
2. **Order in which aggregations consume an exceptional calculation state.** GROUPBY prepares aggregates before sorting. PIVOTBY calculates preliminary ranking aggregates and subsequently calculates displayed values. G:475–478,686–769,858–902,1016–1024,1242–1250,1360–1404. A preliminary calculation can change which visible result receives `#NUM!`. This is a hypothesis to test, not an established description of Excel.
3. **Whole-call failure versus errors placed in cells.** K:73 and K:76 expect `#VALUE!` and `#CALC!` respectively, while DNA constructs arrays containing errors. Examine the multiple-value and multiple-function validation paths. G:128,657,1234–1236.

For K:77–85 the formula does not identify the producer of the referenced spill. Recover the original sheet layout before assigning a more specific cause.

**Repair:** Compare the unwrapped spill's shape, row keys, numeric values and error locations first. Correct the producer and rerun the ARRAYTOTEXT wrapper afterward. The serializer should never reorder rows or invent an error to match a recorded string.

### E. TEXTSPLIT loses the array type — four direct rows, many dependent cases

**Confidence: certain.**

K:4419,4421–4423 contain a TEXTSPLIT result used as `pad_with`. Excel rejects it as an array, including when the outer split requires no padding.

TF:554–556 changes a successful one-cell array into scalar text. TF:584 rejects a real array in `pad_with`. The scalar shortcut prevents the rejection.

There is independent evidence in callers. K:91,93,97,147–149,270–279,804–805,4227–4231,4430–4441,4446–4458,4570–4577 includes differences in TYPE, numeric aggregation, lifted text functions and reshape functions. The recurring signature is array type 64 being replaced by scalar text type 2.

**Rule:** A successful TEXTSPLIT result is an array of its actual dimensions, including 1×1. Displaying that array in a worksheet cell does not change the expression's type.

**Repair:** Remove the scalar-return branch and use TF:557–565 for every successful shape. Check argument treatment in `crates/calc-catalogue/src/arguments.rs:141` and `catalogue/ported.rs:668`.

There is a regression trap. FT:2781–2789 currently expects direct scalar text results through `tests/f1_support/mod.rs:290–297`. Replace those particular expectations with exact array-shape and element assertions, and separately test worksheet presentation. Do not weaken the shared text assertion.

History also deserves attention. `fc14a7fde` attempted the one-cell change and `17cfe27d8` reverted it. Review their dependent failures before landing the repair again.

### F. TEXTSPLIT accepts an oversize result — one row

K:4420 records `#VALUE!` for an expression whose computed input expands to 40,000 units. DNA returns 40000 through LEN.

T:45–52 establishes that LEN itself accepts such computed text. TM:196–216 and TF:539–565 impose no corresponding cell-length check during splitting.

**Likely rule:** A split cannot publish a cell exceeding 32,767 UTF-16 units. The competing possibility is that TEXTSPLIT rejects the entire input first.

**Repair:** Determine the boundary with two individually short pieces whose combined input exceeds the limit. Put the check at the earliest stage supported by that experiment. Do not change LEN or impose a universal 32,767-unit limit on intermediate text.

### G. Unread surrogate in TEXTSPLIT — one row

K:4418 explicitly records an unread Excel text containing a lone surrogate.

The split scanner works on UTF-16 units, TM:177–215. Splitting an emoji on its high surrogate can legitimately leave a low surrogate at the start of the next cell.

**Repair:** Compare the result through `UNICODE`, `LENB` and `INDEX`, or a lossless UTF-16 capture. A displayed replacement glyph is insufficient evidence of a kernel mismatch.

### H. TEXTJOIN receives a WRAPROWS refusal — one row

K:4415 identifies function ID `310.14` as the refusal. Its nested expression is `WRAPROWS({1,2,3},E2)`.

The relevant path is `catalogue/arrays.rs:365–382,511–529` and `ported/dynamic_array_reshape_family.rs:535–574`. TEXTJOIN subsequently converts the produced cells at T:438–465.

**Likely rule:** A successful wrap of three values into two columns supplies `#N/A` as the fourth cell by default. TEXTJOIN encounters that error.

The earlier suggestion that E2 contains `"200%"` is a claim in `~/codex-runs/cfr2/out/B22-cube-functions.md:163`. I did not establish the cell content independently. Test both numeric and text counts.

### I. REPT and RIGHTB disagree on one exceptional count — two rows

K:4211 and K:4214 expect `#NUM!`. DNA gives `#VALUE!` for REPT and empty text for RIGHTB.

The original layout is recorded in `tools/xtask-harness/cell-context/functions-text14-s25-text-pieces.json:1`. A9 is generated by rounding the very large number in A8.

The current local decisions are T:88–109,132–137,528–534 and TK:397–415. Their comments cite separate experiments supporting the current behavior.

**Unresolved distinction:** An error produced while evaluating the count must propagate. An exceptional numeric value that successfully reaches the kernel may be handled differently. Compare direct, stored, negated and recalculated forms before modifying either local decision. The shared reader lane owns the general representation.

---

## 4. Numerical kernels to retain and the parts to replace

### 4.1 Decimal text to binary64

**Recommendation: retain the existing 15-digit, extended-precision decimal scaler.**

The best-supported algorithm is Excel's measured decimal-reading routine, using the workspace's emulation of x87 operations at 64-bit significand precision.

1. Read sign, digits, decimal scale, exponent and applicable percent.
2. Remove leading zero digits.
3. Check the decimal position, including for a zero coefficient, against `[-308,308]`.
4. Retain at most 15 significant digits by truncation.
5. Add the number of dropped digits to the scale.
6. Multiply the coefficient by tabulated powers of ten in low-hexadecimal-digit-first order, with each product rounded to extended precision.
7. Store once as binary64 and flush a subnormal text conversion to zero.

V:496–520, `ported/excel_numeric/round15.rs:58–88`.

Supporting exact observations:

| Input | Recorded output bits | Source |
|---|---|---|
| `"0.526151728402037"` | `3fe0d63c26470f58` | DT:894–909 |
| `"0.757980888354922"` | `3fe8416122cf4700` | DT:896–903 |
| `"0.811932786917339"` | `3fe9fb5a77cb8600` | DT:896–903 |
| NUMBERVALUE `"2.22507385850720e-306%"` | `0000000000000000` | DT:925–931 |
| NUMBERVALUE `"2.22507385850721e-306%"` | `0010000000000011` | DT:925–931 |
| NUMBERVALUE `"%2e309"` | `7fbc7b1f3cac7433` | DT:941–949 |

The distinction between a leading and trailing percent matters. VALUE includes the percentage in the decimal scale. NUMBERVALUE strips trailing percentages and divides the stored result successively. V:478–489, TF:875–898, TM:14–33.

For mixed fractions compute the quotient, divide that quotient by 100 when applicable, and add it to the separately scaled whole number using extended addition. V:480–489,524–557.

I found no evidence justifying a standard-library decimal conversion, single binary64 `powi` multiplication or arbitrary-precision correctly rounded replacement.

### 4.2 Date and time

**Recommendation: retain the serial construction and storage order.**

The scanner turns fields into a clock and calendar date. It rounds fractional seconds to milliseconds first, then computes:

```text
clock = ((hours × 3600 + minutes × 60) + (seconds + fraction)) / 86400
serial = store_binary64(extended_add(day, stored_clock))
datevalue = floor(serial)
timevalue = serial - floor(serial)
```

V:721–760,1002–1020, `catalogue/dates.rs:390–403`.

Recorded evidence distinguishes this from extracting the time before addition:

| Input | VALUE bits | TIMEVALUE bits |
|---|---|---|
| `"0:240"` | `3fc5555555555555` | `3fc5555555555555` |
| `"2020/01/02 0:240"` | `40e5670555555555` | `3fc5555555540000` |

DT:1530–1558.

The millisecond boundary is similarly concrete. `"0:0:0.0004999"` produces zero, `"0:0:0.0005"` produces `3e48daea1d7f4cf7`, and `"23:59:59.9995"` produces a whole day. DT:2307–2319.

The likely source is the measured Excel field scanner and its stored serial arithmetic. There is insufficient reason to identify it with a particular external date library.

### 4.3 Binary64 to displayed decimal

**Recommendation: preserve the common decimal writer. Replace duplicated format interpretation.**

Q:348–432 implements two paths.

- For `1 ≤ |x| < 65536`, split the integer and fraction, represent the fraction in Q0.64, add the tabulated half-unit for the remaining significant places, propagate carry and extract decimal digits.
- Otherwise estimate the decimal position with the integer equivalent of `ceil((binary_exponent+1)/3.3219)`, scale through the extended-precision power table, correct the position if necessary, and extract rounded digits from the fixed-point fraction.

The constant `3.3219` is conspicuous, but the source documents discriminating exponent experiments. Q:394–404. See also `docs/articles/last-bit-number-text.md:20–43`.

F:206–223 subsequently rounds the 15-digit representation to the requested decimal places. Formatting to places directly from the original binary64 can produce a different answer.

The ordinary numeric formatter scales percent before dividing by grouping powers, while scientific formats retain a literal percent. F:827–835,952–959.

For scientific notation, preserve the engineering-width calculation, grouping reserve of four places, exponent carry and measured subnormal behavior. F:1305–1362. The positive high-word-zero boundary is described at C:280–317 and F:1317–1324.

### 4.4 Fraction formatting

Two different algorithms are already identifiable.

**Fixed denominator.** For a nonnegative remainder, compute an extended product with `1 + 2^-52`, store to binary64, multiply by the denominator in extended precision, store again, then round halfway away from zero. F:2122–2139.

FT:779–788 distinguishes adjacent inputs:

| Binary64 input | Format | Excel |
|---|---|---|
| `3fe7fffffffffffd` | `?/2` | `1/2` |
| `3fe7fffffffffffe` | `?/2` | `2/2` |

The current source also reports measurements across different denominators for which a fixed absolute epsilon would fail. F:2125–2133.

**Variable denominator.** Compute continued-fraction convergents in binary64. Stop before exceeding the requested denominator width, capped at seven digits, or when the next numerator product reaches `2^31`. Test the product before adding the preceding numerator. F:2241–2248,2276–2300.

**Replacement needed:** A single token-based fraction layout. Make the lexer distinguish active grouping, protected literal space, integer slots, numerator slots and denominator tokens. Derive the mixed-fraction conflict from the token roles. Resolve the four-place weight limit experimentally before retaining or replacing it.

### 4.5 Date formatting

Retain the existing separation between serial rounding and calendar conversion. The date writer adds the half-unit in days, then separates clock components through successive stored multiplications by 24, 60 and 60. D:377–420,1390–1414.

FT:1781–1787 contains adjacent binary64 serials `40efb93ffff3dd1b` and `40efb93ffff3dd1c` that cross a calendar-year boundary at second precision. These provide a strong regression control.

### 4.6 Tolerant counts and currency positions

The common count calculation is:

```text
floor(store_binary64(extended_add(x, 2^31))) - 2^31
```

TK:24–34. It explains the observed tolerance at positive and negative integer boundaries. It is substantially better supported than separate epsilon comparisons.

DOLLAR applies it to the magnitude of places while retaining the original sign. FT:347–357 distinguishes the value `1−2^-22−2^-33` from the binary64 immediately below it.

The extreme negative-place path should eventually use a single explicit signed decimal-position calculation. Its input must be the decimal representation actually used by the formatter. The readback-to-zero case for very small values has independent controls at FT:2935–2958. Do not simplify it to an input-magnitude test.

---

## 5. Questions for Excel

The following are **predictions**, including deliberately discriminating conjectures. They are not new recorded results.

Use separate small sheets under English Excel for Windows. Record the build, application decimal and thousands separators, `International` separator readings, culture, date system, compatibility version and calculation date. Use a fresh calculation process for the conflicting cases. Capture exact numeric bits and spill shapes.

Unless specified otherwise, predictions assume compatibility version 2, the 1900 date system, en-ZA with decimal point and space grouping, and calculation year 2026. Repeat the separator-specific cases with comma grouping. Use actual cell ranges as well as array constants, following `docs/research/fuzz-playbook.md:12–21,96–105`.

### A. TEXT formats and currency

| Formula | Prediction | Purpose |
|---|---|---|
| `=TEXT(42.5,"12,2")` | `"12,2"` with space grouping, `"122"` with comma grouping | Active grouping token |
| `=TEXT(-0.001,"12,2")` | `"122"` under comma grouping | Rounded literal-digit sign |
| `=TEXT(-0.1,"""365""")` | `"-365"` | Quoted literal versus numeric literal |
| `=TEXT(4186,"1.0")` | `"14186.0"` | Implicit integer slot |
| `=TEXT(1E307,"0%")` | `#VALUE!` | Percent overflow |
| `=TEXT(1E307,"0.0E+00%")` | `"1.0E+307%"` | Scientific percent |
| `=TEXT(999.96,"##0.0E+0")` | `"1.0E+3"` | Engineering carry |
| `=TEXT(0.75-3*2^-53,"?/2")` | `"1/2"` if the arithmetic retains the intended bits | Fixed denominator threshold |
| `=TEXT(0.75-2*2^-53,"?/2")` | `"2/2"` | Neighboring threshold |
| `=TEXT(0.333333333333333,"?/???")` | Fraction representing `1/3` with alignment spaces | Continued fraction |
| `=TEXT(1.25,"# ?/?")` | `#VALUE!` under the measured space-group format | Mixed-fraction conflict |
| `=TEXT(1.25,"#"" ""?/?")` | `"1 1/4"` provisionally | Protected separator |
| `=TEXT(1.25,"#\ ?/?")` | Same as quoted space provisionally | Escape equivalence |
| `=TEXT(0.25,"0/4a.090909090099")` | Doubtful. Current weight saturation predicts a fixed denominator of one, unrestricted weights predict approximation | Four-place saturation |
| `=LEN(TEXT(REPT("a",255),0))` | 255 | Output boundary |
| `=TEXT(REPT("a",256),0)` | `#VALUE!` | Output boundary |
| `=TEXT(1,REPT("a",256))` | `#VALUE!` | Format boundary |
| `=TEXT(TRUE,0)` | `"TRUE"` | Logical input |
| `=TEXT(NA(),TRUE)` | `#N/A` | Error priority |
| `=TEXT("abc","0;0;0;""x""@")` | `"xabc"` | Text section |

For decimal-writing boundaries, also compare these under `TEXT`, `DOLLAR` and `USDOLLAR` with enough decimal places to expose the digits:

```excel
=TEXT(1-2^-53,"0.000000000000000")
=TEXT(1,"0.000000000000000")
=TEXT(1+2^-52,"0.000000000000000")
=TEXT(65536-2^-37,"0.0000000000")
=TEXT(65536,"0.0000000000")
=TEXT(65536+2^-36,"0.0000000000")
```

Prediction: the three values around each boundary render identically at the indicated precision. Also record the actual input bits before accepting that conclusion.

Currency-specific controls:

| Formula | Prediction |
|---|---|
| `=DOLLAR(1234.567)` | `"R1 234.57"` |
| `=USDOLLAR(-1234.567,1)` | `"-R1 234.6"` |
| `=DOLLAR(1234.567,)` | `"R1 235"` |
| `=DOLLAR(12345.6789,1-2^-22-2^-33)` | `"R12 345.7"` |
| `=DOLLAR(12345.6789,1-2^-22-2^-33-2^-53)` | `"R12 346"` |
| `=DOLLAR(-0.4,0)` | `"-R0"` |
| `=DOLLAR(-0.4,-0.8)` | `"R0"` |
| `=LEN(DOLLAR(1,127))` | 130 |
| `=DOLLAR(1,128)` | `#VALUE!` |
| `=DOLLAR(1.7E308,-309)` | `"R0"` |
| `=DOLLAR(-0.001,-2147483646)` | `"R0"` |
| `=DOLLAR(-0.001,-2147483647)` | `"-R0"` |
| `=DOLLAR(-0.0001,-2147483646)` | `"-R0"` |
| `=DOLLAR(-(2^-1022),-2147483647)` | `"R0"` |
| `=DOLLAR(-1E-300,-1E10)` | `"-R0"` |
| `=USDOLLAR(1,NA())` | `#N/A` |

Repeat the sign-position cases with `-0.01`, `-0.001`, `-0.0001`, powers of ten around `1E-300`, and the two neighboring binary64 values around each position threshold. The prediction is that the sign transition moves by one place for each change in the decimal position, except when decimal readback produces zero.

### B. Exceptional scientific formatting

Recreate the original A10 and A11 cells from the recorded sheet, preserving their formula lineage. As an independent candidate generator use:

```excel
=ROUND(2^1023*(2-2^-52),-308)
```

Check the generated value against the original before treating them as equivalent. The earlier reading `~/codex-runs/cfr2/out/S02-text-formats.md:260–262` is a lead here.

For each sign, ask the following independently with the original cell, the fresh generator and ordinary numeric zero.

| Formula | Provisional prediction for exceptional value |
|---|---|
| `=TEXT(A10,"0.0E+0")` | `"0.0E+0"` |
| `=TEXT(A10,"[Red]0.0E+0")` | `"0.0E+0"` |
| `=TEXT(A10,"[Blue]0.0E+0")` | `"0.0E+0"` |
| `=TEXT(A10,".0E+0")` | `".0E+0"` |
| `=TEXT(A10,"#0.0E+0")` | `"00.0E+0"` |
| `=TEXT(A10,"##0.0E+0")` | `"000.0E+0"` |
| `=TEXT(A10,"0000E+0")` | `"0000E+0"` |
| `=TEXT(A10,"0""a""0.0E+0")` | `"0a0.0E+0"` |
| `=TEXT(A10,"##0.0E-0")` | `"000.0E0"` |
| `=TEXT(A10,"0;0;##0.0E+0")` | `"000.0E+0"` |
| `=TEXT(A10,"0.00")` | `#VALUE!` provisionally |

Repeat with comma grouping and `#,##0.0E+0`, predicting `"0,000.0E+0"` under the later sweep's interpretation.

Capture `ISERROR`, `TYPE` and the ordinary producer's result alongside them. The important discriminator is whether repeated runs change the reported result while the input and format remain fixed.

### C. Calendar month names

Start with the same Excel value evaluated once within each formula.

```excel
=LET(t,TEXT(45553,"[$-80000]mmmmm"),HSTACK(LEN(t),LENB(t),IFERROR(UNICODE(t),-1)))
```

Prediction: lengths `1,1`. The final integer is unresolved. The recorded possibilities include 105, 109 and 101. Record zero separately if returned.

| Formula | Prediction |
|---|---|
| `=TEXT(45553,"[$-80000]m")` | `"13"` |
| `=LEN(TEXT(45553,"[$-80000]mmm"))` | 0 |
| `=LEN(TEXT(45553,"[$-80000]mmmm"))` | 0 |
| `=LEN(TEXT(45553,"[$-80000]mmmmm"))` | 1 |
| `=LEN(TEXT(45553,"[$-80000]mmmmmm"))` | 0 provisionally |
| `=TEXT(45553,"[$-81234]m")` | `"13"` |
| `=TEXT(45553,"[$-80409]mmmmm")=TEXT(45553,"[$-80409]mmmm")` | TRUE for the Hebrew calendar's own name list |
| `=LEN(TEXT(DATE(2239,9,1),"[$-80000]mmmmm"))` | 1 |
| `=TEXT(DATE(2239,9,24),"[$-8040D]mmmm")` | `#VALUE!` |
| `=TEXT(DATE(4502,9,30),"[$-80409]mmmm")` | `#VALUE!` |
| `=ISNUMBER(--TEXT(DATE(4502,9,30),"[$-80409]m"))` | TRUE |
| `=LEN(TEXT(48247,"[$-E0000]mmmmm"))` | 1 |

Repeat with `45540`, `45311`, `48247`, `DATE(2027,9,20)`, `DATE(2030,9,10)` and `DATE(4502,9,29)`. Use `m` to select controls in months 12, 13 and any available month 14. Compare `[$-80000]`, `[$-81234]`, `[$-80CEB]`, `[$-80409]`, `[$-8040D]`, `[$-E0000]` and `[$-110000]`.

For each, compare a single `LET` evaluation, two identical formulas in neighboring cells, a recalculation, a new workbook and a fresh Excel process. The prediction is that genuine calendar-specific lists are stable. The host's missing month-letter result may vary independently of the serial.

For extending the existing capture, see `tools/xtask-harness/cell-context/functions-text-calendar-host-past-twelve.json:3–14`.

### D. VALUE and NUMBERVALUE

#### Ordinary numeric boundaries

| Formula | Prediction |
|---|---|
| `=VALUE("")` | `#VALUE!` |
| `=VALUE(TRUE)` | `#VALUE!` |
| `=VALUE(Z1)` with genuinely blank Z1 | 0 |
| `=VALUE(NA())` | `#N/A` |
| `=VALUE("1234567890123456")` | 1234567890123450 |
| `=VALUE("0.526151728402037")` | `3fe0d63c26470f58` |
| `=VALUE("526151728402037e-13%")` | Same bits |
| `=VALUE("1e307")` | `1E307` |
| `=VALUE("1e308")` | `#VALUE!` under the present decimal-position rule, verify independently |
| `=VALUE("0e308")` | 0 |
| `=VALUE("0e309")` | `#VALUE!` |
| `=VALUE("0.0e309")` | 0 |
| `=VALUE("2.22507385850720e-308")` | 0 |
| `=VALUE("2.22507385850721e-308")` | Positive normal |
| `=VALUE(2^-1022*1.5-2^-1022)` | `2^-1023` |
| `=VALUE("0 123/2")` | 61.5 |
| `=VALUE("1 123/2")` | `#VALUE!` under space grouping |
| `=VALUE("0 32767/32767")` | 1 |
| `=VALUE("0 32768/32767")` | `#VALUE!` |
| `=VALUE("0 000001/2")` | `#VALUE!` |
| `=VALUE("12 7/32 %")` | Stored `0.12` plus stored `(7/32)/100` through extended addition |
| `=VALUE("R12%")` | `#VALUE!` |
| `=VALUE("12€")` | 12 |
| `=VALUE("12R")` | `#VALUE!` |

The `1e308` experiment is especially valuable. The common reader's position test at V:501–504 and the plain-decimal fast path at TF:84–88 must make the same decision.

#### Separator, percent and Unicode boundaries

| Formula | Prediction |
|---|---|
| `=NUMBERVALUE("")` | 0 |
| `=NUMBERVALUE("%%")` | 0 |
| `=NUMBERVALUE("12.34",,)` | `#VALUE!` |
| `=NUMBERVALUE("12.34",".",".")` | `#VALUE!` |
| `=NUMBERVALUE("1,234.5",".abc",",xyz")` | 1234.5 |
| `=NUMBERVALUE("2.500,27",",",".")` | 2500.27 |
| `=NUMBERVALUE("12.34"," ")` | 1234 under measured space grouping |
| `=NUMBERVALUE("12.34",UNICHAR(160))` | 12.34 |
| `=NUMBERVALUE("1e3,0",".",",")` | `1E30` |
| `=NUMBERVALUE("1.2,3",".",",")` | `#VALUE!` |
| `=NUMBERVALUE("1e-3","Hello World","e")` | 46025 |
| `=NUMBERVALUE("3.5%%",".",",")` | Stored `3.5/100/100` |
| `=NUMBERVALUE("%2e309",".",",")` | `7fbc7b1f3cac7433` |
| `=NUMBERVALUE("2e309%",".",",")` | `#VALUE!` |
| `=NUMBERVALUE("2.22507385850721e-306%",".",",")` | `0010000000000011` |
| `=NUMBERVALUE("12"&CHAR(9)&"34",".",",")` | 1234 |
| `=NUMBERVALUE("12"&UNICHAR(8239)&"34",".",",")` | `#VALUE!` |
| `=NUMBERVALUE("12"&UNICHAR(8239)&"34",UNICHAR(8239),",")` | 12.34 |
| `=NUMBERVALUE("1",REPT(".",255),",")` | 1 |
| `=NUMBERVALUE("1",REPT(".",256),1/0)` | `#VALUE!` |
| `=VALUE("1"&UNICHAR(1634)&"3")` | 123 on the measured host |
| `=VALUE("1"&UNICHAR(65298)&"3")` | `#VALUE!` |
| `=VALUE("1"&UNICHAR(4970)&"3")` | 123 for Ethiopic digit two |
| `=VALUE("1e"&UNICHAR(4970))` | `#VALUE!` provisionally |

Generate the same digit controls at the beginning, middle, decimal fraction, exponent, mixed numerator and date field. Include the code points immediately before and after each accepted digit set in V:157–160.

### E. DATEVALUE and TIMEVALUE

| Formula | Prediction |
|---|---|
| `=DATEVALUE("1/3")` | 46025 in 2026 |
| `=DATEVALUE("2/24")` | 46077 in 2026 |
| `=DATEVALUE("2/29")` | `#VALUE!` in 2026 under YMD order |
| `=DATEVALUE("29/2")` | 1 February 2029 under the current YMD fallback |
| `=DATEVALUE("29/2/1")` | 1 February 2029 |
| `=DATEVALUE("30/2/1")` | 1 February 1930 |
| `=DATEVALUE("1900/2/28")` | 59 |
| `=DATEVALUE("1900/2/29")` | 60 |
| `=DATEVALUE("1900/3/1")` | 61 |
| `=DATEVALUE("1904/1/1")` | 1462, or 0 in a 1904 workbook |
| `=DATEVALUE("1903/12/31")` | `#VALUE!` in a 1904 workbook |
| `=DATEVALUE("9999/12/31")` | 2958465 |
| `=DATEVALUE("9999/12/31 24:00")` | 2958466 provisionally, tests validation order |
| `=DATEVALUE("2024/002/1")` | `#VALUE!` |
| `=DATEVALUE("1 janu 2024")` | 45292 |
| `=DATEVALUE("1 ju 2024")` | `#VALUE!` |
| `=DATEVALUE("1 juni 2024")` | `#VALUE!` |
| `=DATEVALUE("123")` | `#VALUE!` |
| `=DATEVALUE("0:240")` | 0 |
| `=TIMEVALUE("2020/01/02")` | 0 |
| `=TIMEVALUE("0:240")` | `3fc5555555555555` |
| `=TIMEVALUE("2020/01/02 0:240")` | `3fc5555555540000` |
| `=TIMEVALUE("0:240:60")` | `#VALUE!` |
| `=TIMEVALUE("0:240 PM")` | `#VALUE!` |
| `=VALUE("24:00")` | 1 |
| `=TIMEVALUE("24:00")` | 0 |
| `=VALUE("12:30.5")` | `750.5/86400` |
| `=VALUE("0:0:0.0004999")` | 0 |
| `=VALUE("0:0:0.0005")` | `3e48daea1d7f4cf7` |
| `=VALUE("23:59:59.9995")` | 1 |
| `=TIMEVALUE("23:59:59.9995")` | 0 |
| `=TIMEVALUE("12:00 AM")` | 0 |
| `=TIMEVALUE("12:00 PM")` | 0.5 |
| `=TIMEVALUE("13:00 PM")` | `#VALUE!` |
| `=TIMEVALUE(NA())` | `#N/A` |

Repeat two-component dates in a leap year, under MDY and DMY profiles, and across December/January. The prediction is that valid day/month readings take precedence over month/year fallback, using the current calculation year.

For the less-established clock grammar, compare:

```excel
=VALUE("1:02.3")
=VALUE("1:02.3:4")
=VALUE("1:02:03.4")
=VALUE("1:02:03.4.")
=VALUE("1:02:03.0000000005")
=VALUE("0:9999")
=VALUE("0:10000")
```

The current grammar predicts 62.3 seconds, 3723.3 seconds and 3723.4 seconds respectively for the first three, expressed in days. The fourth tests the final-point scaling rule and may change the fractional component. The fifth should round to zero fractional seconds. The last two should be accepted and rejected respectively. V:721–760,779–831, DT:1530–1545.

### F. TEXTSPLIT and downstream type preservation

| Formula | Prediction |
|---|---|
| `=TYPE(TEXTSPLIT("p",","))` | 64 |
| `=TYPE(TEXTSPLIT("p,",",",,TRUE))` | 64 |
| `=TYPE(INDEX(TEXTSPLIT("p",","),1,1))` | 2 |
| `=TYPE(LEN(TEXTSPLIT("p",",")))` | 64 |
| `=COUNT(TEXTSPLIT("123",","))` | 0 |
| `=SUM(TEXTSPLIT("123",","))` | 0 |
| `=AVERAGE(TEXTSPLIT("123",","))` | `#DIV/0!` |
| `=TEXTSPLIT("a,b",",",";",FALSE,0,TEXTSPLIT("p",","))` | `#VALUE!` |
| `=TEXTSPLIT("a,b;c",",",";",FALSE,0,{"p"})` | `#VALUE!` |
| `=TEXTSPLIT("a,b;c",",",";",FALSE,0,"p")` | Two rows `a,b` and `c,p` |
| `=TEXTSPLIT("a,b;c",",",";",FALSE,0,Z1)` with blank Z1 | Last cell numeric 0 |
| `=TEXTSPLIT("a,b;c",",",";",FALSE,0,NA())` | Last cell `#N/A` |
| `=TEXTSPLIT("",",")` | `#VALUE!` |
| `=TEXTSPLIT(",,,",",",,TRUE)` | `#CALC!` |
| `=TEXTSPLIT("xaby",{"a","ab"})` | `x`, `y` |
| `=TEXTSPLIT("xaby","a","ab")` | `x`, `by` |
| `=TEXTSPLIT("a;,;b",",",";",TRUE)` | Two rows, `a` and `b` |
| `=TEXTSPLIT("aXa","x",,FALSE,1.9)` | `a`, `a` |
| `=TEXTSPLIT("aXa","x",,FALSE,2)` | `#VALUE!` |
| `=TEXTSPLIT("a,b",,,1/0)` | `#DIV/0!` |

The length experiments should avoid `&` after expansion, because its truncation is itself unmeasured in nested calls.

```excel
=LEN(TEXTSPLIT(REPT("a",32767),","))
=LEN(TEXTSPLIT(REGEXREPLACE(REPT("a",16384),"a","bb"),","))
=COLUMNS(TEXTSPLIT(REGEXREPLACE(REPT("a",8192)&","&REPT("a",8192),"a","bb"),","))
=INDEX(TEXTSPLIT(REGEXREPLACE(REPT("a",16384)&",z","a","bb"),","),1,2)
```

Predictions:

1. 32767.
2. `#VALUE!`.
3. 2 if the limit belongs to each piece. `#VALUE!` if it belongs to the input.
4. `#VALUE!` if one oversized published piece invalidates the entire array. `"z"` if the error belongs only to that piece.

Also repeat the third experiment with a row delimiter. These are small linear operations.

### G. UNICODE, LEN, LEFT, RIGHTB and FIND

Use actual fixture cells holding these UTF-16 sequences:

- B1 contains 😀, U+1F600.
- B2 contains its high surrogate U+D83D.
- B3 contains its low surrogate U+DE00.

The existing surrogate fixtures can supply them. If constructing through worksheet functions, first verify the resulting units with LENB and UNICODE.

| Formula | Prediction |
|---|---|
| `=UNICODE(B1)` | 128512 |
| `=UNICODE(B2)` | `#VALUE!` |
| `=UNICODE(B3)` | 56832 |
| `=UNICODE(B3&B2)` | 56832 |
| `=UNICODE(B2&B3)` | 128512 |
| `=UNICODE("")` | `#VALUE!` |
| `=UNICODE(REPT("a",255))` | 97 |
| `=UNICODE(REPT("a",256))` | `#VALUE!` |
| `=UNICODE(INDEX(TEXTSPLIT("a"&B1&"b",B2),1,2))` | 56832 |
| `=LENB(INDEX(TEXTSPLIT("a"&B1&"b",B2),1,2))` | 2 |
| `=LEN(B1&B1&B1)` | 3 in version 2, 6 in version 1 |
| `=LEN(B2)` | 0 in version 2, 1 in version 1 |
| `=LEN(B3)` | 1 |
| `=LEN(B2&"a")` | 2 |
| `=LEN("a"&B2)` | 1 in version 2, 2 in version 1 |
| `=LEN("e"&UNICHAR(769))` | 2 |
| `=LENB(LEFT(B1&B1&B2,2))` | 4 |
| `=LENB(LEFT(B1&B1&B2,3))` | 3 |
| `=LENB(LEFT(B1&B1&B2,4))` | 4 |
| `=LENB(LEFT(B1&B1&B2,5))` | 5 |
| `=LEFT("abc",-0.01)` | `#VALUE!` |
| `=LEFT("abc",1-2^-22-2^-33)` | `"a"` |
| `=LEFT("abc",1-2^-22-2^-33-2^-53)` | `""` |
| `=RIGHTB("abc",2147483648)` | `"abc"` |
| `=RIGHTB("a"&B1,1)` | B1 under the measured single-byte behavior |
| `=FIND("b",B1&"b")` | 2 in version 2, 3 in version 1 |
| `=FIND(B3,B1)` | `#VALUE!` in version 2, 2 in version 1 |
| `=FIND("a"&B2,"ba")` | 2 in version 2 |
| `=FIND("","abc",4)` | 4 |
| `=FIND("","abc",5)` | `#VALUE!` |
| `=FIND("b","abc",)` | `#VALUE!` |
| `=FIND("b","abc",1/0)` | `#DIV/0!` |

For LEFT, repeat with one to four emoji, an intervening ASCII character and one or two terminal high surrogates. Verify the predicted raw-unit fallback without assuming monotonic output length.

For RIGHTB, repeat under actual Japanese, Korean and Chinese profiles:

```excel
=RIGHTB("A漢",1)
=RIGHTB("A漢",2)
=RIGHTB("A漢",3)
=RIGHTB("漢A",2)
```

Provisional predictions are a padding space for a cut double-byte character, `"漢"`, `"A漢"` and `" A"` respectively. The first and fourth are particularly uncertain. Capture LENB and UNICODE as well as displayed text. This domain is currently refused at T:79–85.

For the held FIND question, K:5009:

```excel
=FIND("b",REGEXREPLACE(REPT("a",16385),"a","aa")&"b")
=FIND("b",REGEXREPLACE(REPT("a",16385)&"b","a","aa"))
```

Prediction: the first gives `#VALUE!` if nested concatenation truncates like the top-level operator. The second gives 32771. If both give 32771, investigate `catalogue/text.rs:34–39,63–70` before FIND.

### H. REPT and exceptional counts

| Formula | Prediction |
|---|---|
| `=LEN(REPT("a",32767))` | 32767 |
| `=REPT("a",32768)` | `#VALUE!` |
| `=REPT(REPT("a",255),0)` | `""` |
| `=REPT(REPT("a",256),0)` | `#VALUE!` |
| `=REPT(REPT("a",256),1/0)` | `#DIV/0!` |
| `=REPT("a",0.99999999)` | `""` |
| `=REPT("a",-0.00000001)` | `#VALUE!` |
| `=REPT("a",1.99999999)` | `"a"` |
| `=REPT("",2147483648)` | `#VALUE!` |
| `=REPT("",NA())` | `#N/A` |

Use the original A9, and independently generate the exceptional count in E1. Ask:

```excel
=ISERROR(A9)
=ISERROR(E1)
=TYPE(A9)
=TYPE(E1)
=REPT("a",A9)
=REPT("a",E1)
=RIGHTB("abc",A9)
=RIGHTB("abc",E1)
=LEFT("abc",E1)
```

Repeat with the negative exceptional value and the producer expression directly embedded in the caller.

Prediction: a real `#NUM!` input propagates through all three functions. For a successfully passed exceptional number, the present isolated evidence predicts `#VALUE!`, `""` and `"abc"` respectively. If A9 and E1 have identical observable input behavior and consistently disagree in the same function, preserve the complete original calculation sequence as evidence.

### I. ARRAYTOTEXT and TEXTJOIN

| Formula | Prediction |
|---|---|
| `=ARRAYTOTEXT({1,"a";TRUE,#N/A},1)` | `{1,"a";TRUE,#N/A}` |
| `=ARRAYTOTEXT({"a""b",""},1)` | `{"a""b",""}` |
| `=ARRAYTOTEXT({1,#N/A})` | `"1, #N/A"` |
| `=ARRAYTOTEXT(NA(),1)` | `#N/A` |
| `=ARRAYTOTEXT({1,2},2)` | `#VALUE!` |
| `=ARRAYTOTEXT(Z1,1)` with blank Z1 | `#VALUE!` |
| `=LEN(ARRAYTOTEXT(REPT("a",32763),1))` | 32767 if the scalar is enclosed in braces and quotes |
| `=ARRAYTOTEXT(REPT("a",32764),1)` | `#CALC!` under the same interpretation |
| `=TEXTJOIN({"-","/"},TRUE,{"a","","b","c"})` | `"a-b/c"` |
| `=TEXTJOIN({"-","/"},FALSE,{"a","","b","c"})` | `"a-/b-c"` |
| `=TEXTJOIN(",",FALSE,WRAPROWS({1,2,3},2))` | `#N/A` |
| `=TEXTJOIN(",",FALSE,WRAPROWS({1,2,3},"200%"))` | `#N/A` if text count resolves |
| `=TEXTJOIN(",",FALSE,WRAPROWS({1,2,3},2,"p"))` | `"1,2,3,p"` |
| `=TEXTJOIN(",",TRUE,REPT("a",32767),"")` | `#CALC!` |
| `=LEN(TEXTJOIN("",TRUE,REPT("a",32767),""))` | 32767 |

Run the last two again with an actual blank reference and a cell containing `#DIV/0!`. The expected delimiter-first distinction is documented at T:415–420.

Repeat ARRAYTOTEXT strict and concise with decimal-comma settings, including a 2×2 array constructed with HSTACK and VSTACK to avoid ambiguity in localized array-constant syntax. My prediction is that at least the strict display separators may follow the active array notation. This requires measurement.

### J. Isolate PIVOTBY and GROUPBY ordering

Use the small table:

| A | B | C |
|---|---|---:|
| a | x | 9 |
| a | y | 0 |
| b | x | 1 |
| b | y | 20 |

Enter data in rows 2–5.

```excel
=PIVOTBY(A2:A5,B2:B5,C2:C5,SUM,0,0,-2,0)
=PIVOTBY(A2:A5,B2:B5,C2:C5,SUM,0,0,-2,1)
=PIVOTBY(A2:A5,B2:B5,C2:C5,SUM,0,1,-2,0)
=GROUPBY(A2:A5,C2:C5,SUM,0,0,-2)
```

My provisional predictions:

- With no total column, `a` first if the first visible column controls sorting, or if value sorting is inactive.
- With a displayed total column, `b` first because 21 exceeds 9.
- GROUPBY should have `b` first.

Then change C2:C5 to `{1;20;9;0}`. First-visible-column sorting now predicts `b` first. Unsorted field order still predicts `a`. Aggregate-total sorting predicts `a`.

For the AVERAGE and STDEV.S cases, use unequal group sizes and unequal subgroup means, so that pooling original observations differs from aggregating displayed values. Compare raw `PIVOTBY`, `CHOOSECOLS`, individual `INDEX` results and finally `ARRAYTOTEXT`.

For the exceptional-state cases, retain the original J1 setup from K:68–76. Compare the bare calculation with its `IF(J1,1,2)*0+...` form, with total depths 0 and 1, and with sorting enabled and disabled. My prediction is that preliminary ranking calculations account for at least some missing or relocated `#NUM!` values. Record the first affected cell in each case.

---

## 6. Order of repair

Each step should be independently testable and landable.

1. **Establish the replay baseline.** Rejudge the 169 environment-dependent rows through the existing W:2159–2215 path. Report residual cases by actual environment and exact bits. Keep the original evidence unchanged.
2. **Preserve one-cell TEXTSPLIT arrays.** Remove TF:554–556, replace the direct scalar test expectations with exact array assertions, and run the dependent TYPE, aggregation, lifted-function, padding and reshape cases. Review the previous revert.
3. **Resolve TEXTSPLIT length and surrogate handling.** Establish input versus piece limits. Add the appropriate check. Verify lossless surrogate results through numeric observations.
4. **Separate upstream failures.** Reproduce WRAPROWS on its own and recover the original ARRAYTOTEXT spill producers. Repair each producing operation independently. Leave the wrappers unchanged unless independently isolated tests fail.
5. **Establish the exceptional-number controls.** Coordinate with the shared argument-reader lane. Repeat the scientific, REPT and RIGHTB experiments with matched stored and direct inputs.
6. **Unify scientific section rendering.** Fix point ownership and remove duplicated layout decisions. Apply the confirmed exceptional-number rule only after the contradictory records are reconciled.
7. **Replace the raw mixed-fraction recognizer.** Derive grouping and fraction roles from one token stream. Independently establish the denominator-field arithmetic. Preserve the existing fixed and variable denominator numerical kernels.
8. **Resolve calendar month naming.** Test repeated formulas across fresh Excel processes. Implement only demonstrably stable behavior. Keep an explicit refusal for an irreproducible letter.
9. **Generalize the numeric and date scanner where measurements support it.** Separate host data from grammar, verify Unicode classes and currency placement, and test the two-digit year and leap-year choices. Preserve the decimal scaler and serial storage sequence.
10. **Finish character, currency and locale coverage.** Validate LEFT's failed scan behavior, nested concatenation, RIGHTB's unsupported double-byte profiles and the currency sign-position rule. Exercise both compatibility versions and date systems.

For every numerical change, use fresh Excel cases that did not choose the rule. Keep the existing exact-bit tests and extend the existing fixture sections. The repository's applicable requirements are in `AGENTS.md:12–27`, `docs/research/last-bit-guide.md:18–35`, `docs/research/fuzz-playbook.md:96–105` and `crates/calc-func/CONTRACT.md:5–13`.

---

## 7. Function verdicts

| function | verdict (leave, tidy, check, rework or replace) | one-line reason | special-casing (none, doubtful or clear) |
|---|---|---|---|
| TEXT | rework | Unify format interpretation, resolve contradictory scientific behavior and missing calendar letters. | clear |
| VALUE | check | Strong decimal kernel, host-dependent lexical classification needs independent coverage. | doubtful |
| NUMBERVALUE | check | All listed discrepancies have plausible environment explanations, verify normalization and fallback equivalence. | doubtful |
| DATEVALUE | check | Retain the shared serial reader, verify year expansion, locale order and calendar limits. | doubtful |
| TIMEVALUE | check | Stored serial extraction is supported, unusual field and millisecond rules need fresh boundaries. | doubtful |
| ARRAYTOTEXT | check | Listed disagreements originate in produced arrays, verify locale punctuation and scalar/reference distinctions. | doubtful |
| UNICODE | leave | Measured UTF-16 behavior is coherent, all listed failures originate in TEXT. | none |
| TEXTSPLIT | rework | Incorrect singleton scalarization and an unresolved oversize-cell limit. | clear |
| TEXTJOIN | leave | Existing join and limit behavior is supported, isolate the nested WRAPROWS refusal. | none |
| LEN | leave | Compatibility versions explain the two historical discrepancies. | none |
| LEFT | check | Verify the terminal-high-surrogate fallback and compatibility-version independence. | doubtful |
| RIGHTB | rework | Resolve exceptional counts and implement measured double-byte behavior for refused profiles. | doubtful |
| FIND | check | Character-boundary search is sound on available evidence, nested long concatenation remains unanswered. | none |
| REPT | check | Ordinary bounds are supported, isolate the exceptional-count discrepancy. | none |
| DOLLAR | check | Preserve common formatting, independently establish the extreme signed-position calculation. | doubtful |
| USDOLLAR | check | Current alias and locale behavior are supported, shares DOLLAR's extreme-place uncertainty. | doubtful |

**Bottom line:** I would replace no complete numerical kernel on this evidence. The highest-value product changes are preserving TEXTSPLIT's result type and consolidating TEXT's format interpretation. The highest-value verification is replaying the 169 context-dependent rows before treating them as current worksheet failures. The remaining calendar-letter disagreement cannot honestly be declared solved from the recorded answers alone.