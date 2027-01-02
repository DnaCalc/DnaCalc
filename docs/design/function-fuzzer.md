# The function fuzzer (`cargo xtask fuzz smart`)

One program looks for worksheet functions that answer otherwise than Excel (dc-ztvv.26.134). It takes the
place of the steered, sweep, deep, fractal and patient-zero fuzzers. The workbook fuzzer is a program of its
own ([workbook-fuzzer.md](workbook-fuzzer.md)) and shares its core, `tools/smart-fuzz`.

## Why another one

From 10 to 22 December 2026 the deep fuzzer compared 1.83 billion values in 121 hours of Excel's time and
confirmed 1,009 differences, 922 of them by 15 December. The 1.34 billion values of 19 to 21 December gave 39. Three
things held it back:

- It could not tell which cases show something new. Only RATE, IRR and YIELD had routes marked by hand.
- It asked again what Excel had already agreed on, in code that had not changed.
- Odd numbers crowded out everyday ones, so FORECAST.ETS passed 1,900 random histories and missed the
  season in 185 of 496 ordinary seasonal ones.

Excel's time is the scarce part. Our side makes 18,000 to 47,000 calls a second on one core.

## How it works

1. **It sees which code a call reaches.** The program is built with one counter for each of the 110,507 places in
   CalcFunc and CalcFml where the code can go one way or another (LLVM's inline counters, set by the launcher in
   `tools/xtask/src/covered.rs`, stable Rust, Linux; the Mac's build is untried). The places a call reaches, how often in eight steps, and the
   kind of its answer are the call's behaviours. This holds for every function and needs no marks in the code.
2. **A behaviour is settled only when Excel has agreed on a case that shows it.** The few cases that settle something
   are kept with Excel's answer. Each visit first judges them with today's code: changed code shows as
   differences or as behaviours that are not settled, and is asked again without anyone's doing.
3. **Cases come from many generators**, each an arm with a path `way/detail/FUNCTION`:

   | Way | Cases |
   |---|---|
   | `ordinary` | What people have in workbooks, by the meaning of each argument: money, rates, dates, series with a season, words, criteria. Arguments fit together: a column the table has, a text that is in the other, units of one kind, a period within the loan, counts near the expected one among up to 1E+9 trials, histories with a wave, a peak or steps in each period Formats for TEXT are picked from a list or put together from digits, dates, sections, conditions, colours and language tags; with 40,000 calls that shows about 8,000 behaviours of our TEXT, where the list alone showed about 6,200 |
   | `block` | Ranges lookups and criteria go wrong on: rising with runs of the same number, falling, mixed kinds, sorted words, neighbouring doubles, blanks between, wildcards; what is sought is in the range or just beside |
   | `branch` | Let the function read a range through IF, CHOOSE, IFERROR or IFNA. The chosen range can have a blank or a zero in the same place. In paired statistics and FREQUENCY either argument can come from the branch. |
   | `region`, `shape` | The regions, hint files and designed shapes of the older fuzzers |
   | `designed` | The rows of the designed batches, `tools/xtask-harness/fuzz/batches`, where earlier faults were |
   | `change` | A kept case with one thing changed |
   | `border` | Two neighbouring numbers between which our code goes another way, found by halving |
   | `constant` | Numbers written in the function's own source, and their neighbours |
   | `left-out` | An argument left out between its commas, one the function needs too |
   | `edge` | The last range at the sheet's last column, most often shorter than the others, so that what is read runs off the sheet |
   | `related` | Values that showed a difference in any function, in arguments of the same meaning |

   | `alive` | An everyday call whose numbers are moved to where the answer moves with them. Far out a probability is 0 or 1 whatever the digits |
   | `pair` | An everyday call with two kinds of value put in two single arguments: small whole numbers, nothing, an empty cell, a text, an error |

   GROUPBY, BYROW, BYCOL, SCAN, REDUCE and MAP can take a built-in function. The fuzzer writes one of
   SUM, MAX, MIN, COUNT, COUNTA and AVERAGE in that argument and uses a sheet even during exploration.
   Each change or cut must keep the named function and small ranges. GROUPBY tries missing and repeated
   categories, filters, totals and both sort directions. When two regions tie on the
   same product, the filter has a flag for each sale. A single flag for the two
   fields gives #VALUE! before the sort. MAP pairs two ranges, sometimes of different sizes.
   SCAN and REDUCE try a starting value, a blank cell or an omitted start.

   Some questions put SUM around TRIMRANGE or GROUPBY. They supply two or
   three options in cells or as an array in the formula. A difference in
   which values reach the total can be invisible in a direct call. Both
   exploration and comparison keep the total beside its inputs. On a
   shared sheet the probe reads that single result from column A.

   ROUND, ROUNDUP, ROUNDDOWN, TRUNC, DOLLAR and FIXED also get lists of prices
   and decimal places. The lists run alongside each other or across one another.
   When the last price has no matching digit count, a word such as `pending`,
   a number stored as text, a blank or an existing error can change which error
   reaches that position.

   The `rank-scales` shape mixes ordinary amounts, very large numbers of
   either sign, the largest finite number and the gap to its predecessor.
   MEDIAN reads the list. LARGE and SMALL request three places including
   the middle one. The percentile and quartile functions request the three
   quartiles. AGGREGATE takes one middle rank so the position of the formula
   cannot decide which rank a range supplies.

   FORMULATEXT and ISFORMULA read a formula on a sheet. The first cell calls a named
   aggregate with a small integer, sometimes followed by a cell holding the same
   number directly. Upper, lower and mixed case show how the function name is read
   back. A cut or a mutation must keep a known aggregate and a small integer.

   REGEXTEST and REGEXEXTRACT get pairs of codes such as AB-007 and NY/315. The pattern
   can find both codes or pick out the parts of one. They also read adjacent country flags
   one character at a time, in whole clusters, or starting a cluster inside a flag.

   MATCH, VLOOKUP and HLOOKUP sometimes search for a prefix shared by
   two labels. The first label takes 256 UTF-16 code units and the next
   takes 255. Which one matches decides the position or price. COUNTIF,
   SUMIF, AVERAGEIF and ERROR.TYPE read both lengths in one call. Some
   labels end with a single character that takes two units.

   XMATCH and XLOOKUP also search a row or column of order codes with a regular
   expression. Two codes have three digits after the prefix. The rest have two.
   The search direction decides which of two positions or prices comes back.

   FILTERXML gets orders with repeated fields and labels in two languages. A path can read
   the language attribute directly or use XPath's `lang()` to include inherited languages.
   A log puts a plain date before a timestamp in either elements or attributes. A
   comparison of the whole column then checks how both values were read.
   A document with a path counts as everyday up to the length of a single Excel text
   literal. Just the tags of a few orders can take more than the usual 100 bytes.

   A blank can look like zero once the result reaches a cell. To see the value before that,
   `branch` puts the selection inside the formula, for example `=COUNT(IFNA(#N/A,B1:B3))`.
   The range keeps its selection when a row is cut. The fuzzer uses a sheet for the whole
   expression during exploration and asks Excel that expression as well. MAX gets negative
   amounts. SUM and SUMSQ get a number stored as text, whose contribution can depend on
   whether the function receives a value or a reference. TOROW and TOCOL ignore blanks so
   that changing one to zero can change the length of the result.
   In the everyday sample, one draw in eight for these readers tries the same range
   both directly and through a branch. Each takes a place in the sample and each
   answer is compared with Excel independently. Both count towards `branch`.
   A pair shares input values, but each question occupies its own rows on the sheet.

   Some pairs give TOCOL, TOROW, HSTACK and VSTACK the same rectangle as
   one range and as two areas. Splitting off the first row or column can
   change the order of a scan. A stack can change size and fill gaps with #N/A.

   For functions that read two series, such as SLOPE and SUMXMY2, and for FREQUENCY,
   one in eight `branch` draws puts an error in one cell and passes an empty cell
   through IFNA or IFERROR in the other argument. Either can come first.
   Comparing each formula with Excel shows which error reaches the result.
   Other draws use up to twelve rows so a calculation can still have enough
   observations after skipping a blank.

   FORECAST and FORECAST.LINEAR take a target before the two series.
   Most draws use a number. On the draws with an error and an empty cell,
   the target is text or a second blank passed through IFNA or IFERROR.
   The error between the target and the empty cell can come from a cell
   or appear directly in the formula.

   IFS and SWITCH also get pairs in the everyday sample. The first result or
   the last one returns a blank cell, either directly or through IFNA or IFERROR.
   ISBLANK reads the result before it reaches the sheet. This tests the default
   of SWITCH separately from a matched case.

   One draw in eight also tries a logical argument both ways on our side.
   If TRUE and FALSE give different values, the fuzzer can spend two places
   in the everyday sample on that argument. It leaves the argument out in
   one formula and points to an empty cell in the other. For example, a
   gap in a list of product codes makes the choice visible in TEXTJOIN.
   The two questions count towards `left-out`.

   Half of every round is everyday cases whatever they reach, because a wrong number can come from code that has
   been reached a thousand times. A sixth is what only the function's traits call new.

   **Traits** (`traits.rs`) say what makes a function hard. They are measured on our own code with 200 everyday calls, not
   listed by hand, and a function can have several:

   | Trait | When | What it adds |
   |---|---|---|
   | numerics | Many answers have more digits than a person types | Each new size of an argument or answer is something to settle; the way `alive` |
   | combinations | Two or more single arguments | Each new pair of kinds in two arguments is something to settle; the way `pair` |
   | tables | It takes a range or an array | The ways `block` and `shape`, which go by its arguments |
   | text | It takes or gives text | Shown only; the ways for text go by its arguments |

   Whether a function follows the region is measured apart, by comparing our answers under eight regions, the usual one included (`region` below).
4. **Functions learn from each other.** An arm is rated by new differences and new behaviours for each second. A function
   without a record of its own is rated as others are. A difference in one function brings its relatives (same
   source file or family) forward in the queue and gives them its values. The queue also counts use, changed code, time since
   the last visit, behaviour not yet settled, and what a second of Excel's time gave in the function's last three visits,
   drawn towards that of functions with the same traits. One visit in four goes to the function that has waited longest.
   The service reads at most 64 rows and 64 columns of a spill. The fuzzer checks both dimensions
   of the local result, including for the everyday sample and neighbours of a difference.
   For SEQUENCE and EXPAND it also checks the requested counts before evaluation and
   confirmation. A refusal can otherwise hide the size of the array. Excel can spill a
   different size. A spill it cannot return still counts as unread.

5. **Excel is asked sheets of up to 128 cases** (32 after a deadline missed within the hour, 16 after a second), behind all
   other work, and never a case with a record of stopping it (`cell_never.rs`, `fuzz/known.rs`). When a sheet misses its
   deadline an easy question shows whether the machine is under load; then no case is blamed and the run waits.
   Otherwise its cases are asked again in sheets of 16, and those of a small sheet that is late too are asked alone,
   until one misses the deadline twice. It is recorded as a finding, and the run goes on with another function. The
   answers of the others count as any do. A function has room for four missed deadlines within an hour, earlier runs
   included (`misses.txt`), as the service refuses it to everyone at six. After six of all functions nothing is asked
   until one of them is older than an hour, as each costs the service an Excel. A sheet there was no room to look into is kept in `suspects/`, and the function's next visit begins with it. A function
   whose visit got no answer at all is set aside for six hours. A question the service bars, because it missed a
   deadline within the hour, is left out. When the service itself has trouble the run waits three minutes, at most
   three times.
6. **A new kind of difference is made simple** by cutting it down against Excel, up to 64 cuts at a time.
   During that search the fuzzer tries each formula with the same cells only once. Asking to type an
   argument can leave the question unchanged, for example when it is a range. The final question
   is asked again in a workbook of its own. Only then is it a finding.

## What it leaves

A folder, `~/function-fuzzer` unless given:

| File | Holds |
|---|---|
| `findings.jsonl` | Each finding: the simple case, both answers, the Excel build, culture and separators, the commit, the seed, and whether the numbers are everyday ones |
| `kept/FUNCTION.jsonl` | The cases that settle behaviour, with Excel's answers |
| `visits.jsonl` | One line a visit: asked, agreed, differed, settled, Excel seconds |
| `arms.tsv` | What each arm has been worth |
| `misses.txt` | When questions kept Excel busy past the deadline, in seconds since 1970, and of which function |
| `published.jsonl` | The findings already kept as tests |
| `PAUSE` | Put there by anyone: nothing is asked while it is there, and a run ends |

The `ways` in each new visit give the counts by generator. `asked` counts returned questions before
simplification and `gained` counts the behaviours newly settled by those answers. `attempts` includes
failed requests, reductions and confirmations. Each row gets an equal share of a shared sheet's
Excel time. Service checks count only towards the visit total. Read the arm on each finding to
identify its generator. Several records can have the same cause.

The weights in `arms.tsv` include local work and fade with time. Use the visits to measure a run.
Matching answers are not stored beyond the kept cases: asking again is cheaper.

`cargo xtask fuzz smart recheck` judges all findings with the present code, without Excel, and lists those still open.
`cargo xtask fuzz smart keep` writes the status table that dnacalc.com/status shows, and makes the findings permanent tests: a cell-context set `functions-fuzz-*.json` with the
questions here and Excel's answers in the evidence repository. An answer that may name a folder of the Excel machine is
not written there. The next night's comparison puts every case that still differs in `crates/calc-func/differences.tsv`, and
`docs/maintenance/RESULTS.md` says what happens to it. A wrong answer to everyday input is a P1 bead of its own.

A question that hangs or ends Excel has no answer to compare with. `keep` writes it to `excel-hangs-new.json` in the run's
folder, and a person looks in the records of Windows whether Excel ended: the fuzzer can't always tell that from a hang.
Hangs go into `crates/calc-func/excel-hangs.json`, the public list, with formula and pattern. A formula that ends Excel
stands there by its pattern only; formula and cells stay in a private file, which `questions` takes with `--withheld`.
`cargo xtask excel-hangs status` lists the cases with the Excel versions each was asked on. On a new version `excel-hangs questions --not-on VERSION --out SET` writes the ones to
ask again, `tools/excel-session/cell-context-limited.ps1 -FreshExcel` asks each in an Excel of its own, and
`excel-hangs record --how HOW ANSWERED` adds the readings. The Handbook's page on hangs and crashes is made from this list.
DNA Calc does not copy the behaviour: the list holds its own answer where the formula is given, an error where that fits, and a test holds it to that.

## Measuring it

`run --against PROGRAM --folder F FUNCTION...` lets another build answer in Excel's place: PROGRAM is its harness,
`target/covered/release/xtask-harness`, copied before the fault is put in. A build with an old fault put back asks, and the build without it answers. A finding with
the property "same answer as Excel" that shows the fault means that the fuzzer's questions reach it. No Excel is used, so
this says nothing of what Excel does and neither build knows.

**Old against new, 24 December 2026.** Traits were compared with the fuzzer before them in two ways, without Excel.

- *Narrow differences on Excel's side.* A program between the two builds changed the answer wherever one argument lay
  within 3% of a value, or two arguments had two given values. The places were drawn from questions kept from earlier years,
  so neither fuzzer chose them. Each function was visited twice:

  | Differences | Old met | New met | At 60,000 questions each |
  |---|---|---|---|
  | 149, looked at while the fuzzer was changed | 63, with 61,000 questions | 97, with 122,000 | 63 and 76 |
  | 148 more, not looked at | 53, with 61,000 questions | 88, with 122,000 | 53 and 68 |

  Within the first 40,000 questions the old one is a little ahead (46 to 41), as its visits are shorter and it comes to more functions.
- *Faults in our own code*, a constant or a border changed by program: of 60, both found the same number, 41. The rest showed in
  no answer. So traits help with what is narrow, not with what any everyday call shows.

This covers 105 functions, mostly numeric, financial and date functions. It says nothing of text and tables.

## The same questions on two machines

Without Excel, `cargo xtask fuzz smart questions --out Q.jsonl` writes what the fuzzer would ask of every function, each for the settings
Default, Amd and Intel. `fuzz smart answer < Q.jsonl > A.jsonl` answers them on any machine, and `fuzz smart same Q.jsonl A.jsonl B.jsonl`
lists where two machines differ in any bit; a difference under Amd or Intel is an error. On 24 December 2026 an emulated ARM build and an x86-64 one
gave the same bits on 52,409 questions ([MAC_PLAN.md](../plan/MAC_PLAN.md), section 4).

An Excel that no program of ours reaches, such as Excel for Mac, can be asked with a workbook: `cargo xtask cells book`
(`tools/arm-batch/README.md`).

## Other regions

`fuzz smart region --culture de-DE --out SET` writes questions for the functions whose answers follow the region (62 on 24 December
2026), as a cell-context set. The service's Excel has the PC's own region, so the set is asked in an Excel started under
the other one, as in `docs/research/locale-regions-2026-12-23`.

## The continuous run

The background loop runs `cargo xtask fuzz smart run` from the latest published fuzzer.
Each run keeps the findings, visits and saved cases for the next one. With function names
in `state/FOCUS`, every second run takes only those functions. An empty file leaves every
run to the queue. A separate job rechecks findings and keeps confirmed cases as tests.

## Rules

- Each run uses one Excel at low priority. It checks for `PAUSE` in the run folder and for a reservation
  (`--reserved FILE`, normally `~/codex-runs/EXCEL-RESERVED`) before asking. A pause for low memory or
  disk space clears automatically. A run starts only when the service answers a simple question within a minute.
- Culture and separators are recorded with each answer, and kept answers of other settings are left aside.
- Excel takes the Windows region when it starts. A run names the culture it expects (`--culture`), and answers of
  a worker whose culture or separators differ from the first answer's are set aside, not counted as differences.
- The separators in force are those of Excel's International list. The Excel updated on 25 December 2026 names a comma
  for the thousands in `Application.ThousandsSeparator` and works with the space it lists.
- Excel is asked through its documented interfaces only.
- When our own code does not end a call within 60 seconds, the program shows the call and ends.

## After a new version of Excel

Excel updates by itself, and an update can change an answer: 16.0.20729 passes on an error given to FIELDVALUE, where
16.0.20625 answered #FIELD!. So a fixed set of questions is asked again soon after each new version. It is these sets in
`tools/xtask-harness/cell-context/`: `functions-after-the-update` (errors and arguments left out, 379 functions),
`functions-numbers-after-the-update` (ordinary numbers and texts), `functions-missing-arguments`, `functions-text-after-the-update`, `functions-text-round-2` and `functions-text-round-3`.

1. Copy each set to a folder of its own, since the answers are written beside it. Excel must have the region and the
   separators of the earlier answers (en-ZA, a point, a space).
2. `cargo xtask cells ask SET.json --excel --keep NAME-BUILD` for each, with the new build in the name.
3. `cargo xtask cells versions SET.answers.json` holds the answers against every kept answer of another build. It
   compares only the same formula over the same cells, under the same region and separators.
4. A difference is a candidate. It is a change of version when both answers were read more than once and nothing else
   explains them: the clock, the settings, other cells on the sheet, a fault of the service.

A changed answer keeps both rules; `docs/design/excel-versions.md` says how.

## What it replaced

Taken out on 23 December 2026 (dc-ztvv.26.134). The last commit that holds them is a908c95e7. Their results (visit
logs, found differences, the designed cases asked, the scripts that ran them) are saved in the project's own files, not
here, because they name machines. The differences they found stay in the witness sets and beads.

| Retired | What it did | What does it now |
|---|---|---|
| `fuzz --func F` (steered) | Rounds over regions, weighted towards marked routes in three functions | Counters for all code; the regions are the arm `region` |
| `fuzz sweep`, `sweep-worker` | 64 to 512 cases a function in a fixed order, a bead for each cluster | The queue; one finding for each kind of difference |
| `--fractal-depth`, `boundary` windows | Closed in on borders by powers of ten, of two, then neighbours, and mapped Excel's own border | The arm `border` asks both neighbours at our border; shrinking closes in on Excel's |
| `--patient-zero`, `--resweep` | Took a failing case to related functions, asked again after the fix | The arm `related`; behaviour that a fix changes is unsettled and is asked again |
| `--validate-textures`, `texture` | Kept interesting matching cases | `kept/FUNCTION.jsonl`, cases that settle behaviour |
| `--verify-storage`, `--audit-bank` | Checked that no matching answers were stored | Nothing to check: they are not stored |
| `--all-catalogue --dry-run` | Made 1,000 valid cases of each function without Excel | A test in `spec_gen.rs`, and `fuzz smart explore` |
| `fuzz deep` | 1.83 billion comparisons in 121 hours, up to 1,024 cases a request, designed shapes, a record of what hangs Excel | The run over all functions; the shapes are the arm `shape`; the record is `fuzz/known.rs` |
| `fuzz deep --sheet` | Range functions over one laid-out sheet of columns of many kinds | The arm `block`; all questions go on shared sheets |
| `fuzz coverage` | Added all runs ever made into `crates/calc-func/fuzz-status.tsv` | `fuzz smart keep` makes the table anew from the visits and the differences still open (dc-1xayr) |

The deep fuzzer went after the first live runs of this one; the last commit that holds it is 381437a93. Still in use:
`fuzz batch` (a designed batch asked whole), `fuzz canary` (the canary sets). Hostile files for the file readers are now
`cargo xtask workbook-fuzz files` ([workbook-fuzzer.md](workbook-fuzzer.md)).
