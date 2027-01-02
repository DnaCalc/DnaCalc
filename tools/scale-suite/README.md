# Calculation and navigation at scale

See the measurements and reproduction commands for
[spills and navigation](FINDINGS.md), [repeated aggregates](AGGREGATES.md),
[UNIQUE on mixed keys](UNIQUE.md), [sparse range selection](SLICE.md),
[shared text lookups](LOOKUP.md), [runs of blank cells](GAPS.md),
[sliding references between formulas](WINDOW.md),
[empty columns beside a growing range](PADDING.md),
[blocked spills and linked arrays](WAVE.md),
[sorting with calculated keys](RANK.md),
[filtering wide records](SCREEN.md),
[shared ranges and changing spills](INTERLEAVE.md),
[whole-row and whole-column dependencies](SPAN.md),
[conditional aggregation](CRITERIA.md),
[sparse SUMPRODUCT](PRODUCT.md),
[GROUPBY and PIVOTBY](GROUPING.md),
[repeated use of defined names](NAMES.md),
[names read through INDIRECT](TRACE.md),
[many searches in one spill](GATHER.md),
[histograms and bin counts](HISTOGRAM.md),
[shared ranges in single-cell arrays](ROLES.md),
[order statistics in a spill](ORDER.md),
[conditional chains and totals](BRANCHES.md),
[unions and intersections](AREAS.md),
[looking up worksheets](TABS.md),
[working days and holidays](CALENDAR.md),
[matching text with SEARCH and FIND](TEXTSCAN.md),
[extracting delimited fields](DELIMITER.md),
[What-If Analysis data tables](TRIALS.md),
[formula checks away from What-If tables](ISOLATED.md),
[structured references in Excel tables](RECORDS.md),
[extracting characters from shared text](EXTRACT.md),
[concatenating text with ampersands](JOIN.md),
[implicit intersection and recalculation](IMPLICIT.md),
[dependency levels around array formulas](LEVELS.md),
[scheduling many short formulas](ROUTE.md),
[LET bindings around a LAMBDA](CAPTURES.md),
[reading blanks near array formulas](REACH.md),
[forecasts over shared history](FIT.md),
[choosing among alternatives](CHOICES.md),
[reading formula metadata](FACTS.md),
[database functions and the last used row](LIST-SCAN.md),
[spill placement and line scans](LINES.md),
[occupied ranges beside a dynamic array](OCCUPANCY.md),
[dynamic reads beside fixed references](FOOTPRINT.md),
[discovering a link in a chain](LINKS.md),
[repeated array queries](CARRY.md) and
[INDEX with array indices](PICK.md).

Run from the repository root on Windows with PowerShell 7. Start small. The suite
makes its own macro-free workbooks and never needs a user workbook.

```powershell
cargo build --locked --profile perf -p xtask-harness
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Rows '64,256' -Runs 1
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Rows '256,1024,4096' -Columns '2,8' -Runs 3 -Excel -Out target/scale-first
```

Use a **new** folder for each run. Supply comma-separated lists without spaces.
The Cartesian product of shapes, rows and columns runs once per repetition.
The default is all seven shapes, 256/1024/4096 rows, four columns, three runs,
one requested DNA worker. Use `-Threads` to rerun with another worker count.
`-Excel` adds the installed Excel via the repository's guarded private desktop.
It uses the same files, checks their hashes and opens them read-only. Check
`guard.json` and the number of successful samples before interpreting a run.

## Controlled changes

Every sheet has inputs A1 and A2, B1 = A2 × 2 and a rectangle starting at B3.
The A2 edit has one dependent. The A1 edit changes the entire rectangle.
All shapes of a given size have the same number of result cells.

| -Shapes | What fills the rectangle | Comparison |
| --- | --- | --- |
| grid | One scalar formula per output | Many dependents of A1 |
| spill | One rectangular SEQUENCE | Same values as grid |
| strips | One horizontal SEQUENCE per row | Same values, vary spill count |
| resize | SEQUENCE with A1 rows | Halve height, check cleared tail, regrow |
| direct | One SEQUENCE column and per-row references to its cells | Reader control |
| index | Same, with INDEX of a fixed range | Vary referenced length and reader count |
| hash | Same, with INDEX of B3# | Change only reference form from index |

For readers the first column is part of the requested width. The other columns
add multiples of the height. Each phase checks **every** result against exact
small integers, the local dependent and the active bottom edge. DNA also checks
the reverse and short jumps after each phase. A wrong value, uncleared tail or
wrong jump fails the point. These probes cover exact integer values and blanks,
not general floating-point equivalence.

## Reading results

* `meta.json` records revision, executable hash and settings. Rebuild after a
  source change. A custom `-Runner` may have a different revision.
* `dna.jsonl` and optional `excel.jsonl` store samples. Each DNA point uses a
  fresh process. Excel uses a fresh private session per suite, closing each
  workbook before opening the next. The reported Excel thread count comes
  from its own settings. Generation and disk writes are outside the clocks.
* DNA `open` imports bytes. Excel open can include calculation and disk access.
  DNA `first` drains initial calculation. Excel does a warm-up CalculateFull.
  Then both measure a full calculation, an A2 edit (`local`), an A1 change
  (`edit`) and reversal of the A1 change (`restore`). Edits include calculation
  and publication. DNA also reports the request (including edit dispatch),
  ordering step and remaining evaluation with publication separately.
  Full-output checks are outside those intervals.
* After restoration, `near` jumps from A1 to A2, while `down` and `up` traverse
  column B from B3 to the last output and back. Times are per call. Excel
  Range.End includes COM overhead. DNA calls the host directly and also
  measures Ctrl+End (`used_end`). Compare the first and last four outputs in
  column B (`head4`, `tail4`) via DNA projection or Excel Range.Value2.
  No UI rendering or human input is timed.
* `medians.csv` gives sample count, median and range in microseconds or bytes.
  DNA memory is the process lifetime peak including generation, import and
  checks. `growth.csv` compares adjacent sizes along each axis with the other
  fixed. An exponent of 2 means the measured cost quadrupled per doubling
  over that interval. Compare trends and controls, repeat interesting cases,
  and inspect noise before inferring complexity. Small timings have fixed
  overheads. Different API boundaries preclude direct engine speed ratios.

Use 4 or more rows, 1–1024 columns (2 or more for readers) and at most one
million outputs. The default DNA limits are `-Seconds 45 -PrivateMiB 1536` per
process, sampled every 80 ms. A failure skips equal or larger heights in that
shape and width. Failed samples go to `failures.jsonl` or `excel-errors.jsonl`,
outside the summaries. Partial runs return an error. Only successful DNA
points are sent to Excel. The private Excel job has a separate session timeout
and no per-point memory limit. Keep the Excel batch modest. A stopped run
is a bound on what was tested, never a timing sample or proof of a hang.

For a targeted test of the spill index, try
`-Shapes 'strips,spill' -Rows '16,64,256' -Columns '255,256'`.
Starting at B, an individual horizontal strip then touches 64 or 65 blocks
of four columns. Compare the head and tail reads as strip count increases.
The adjacent-width ratio is more useful here than its exponent.

To repeat the analysis of recorded results use
`pwsh -NoProfile -File tools/scale-suite/report.ps1 -Folder target/scale-first`.
For diagnosis the single-point interface below writes a new file and one JSON
record. It has **no parent resource limits**.

```powershell
target/perf/xtask-harness.exe bench --surface grid 128 4 1 target/example.xlsx
```

## Repeated totals and reference placement

`-Aggregate` uses a separate layout. The two axes are **readers** (the number
of formulas in B) and **inputs** (the length of the range in C). The existing
CSV fields `rows` and `cols` record those axes respectively. All the workbooks
in this family are three columns wide. As with the rectangular suite, give
each invocation a fresh output folder.

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'sum,zero' -Readers '128,512' -Inputs '128,512,2048' -Runs 3 -Excel
```

Use 4–100,000 per axis with at most 32 million reader × input pairs for
dense data, or 8,192² for the two-value sparse controls below. Each
dense input is 1. Every formula in B normalizes the aggregate to give A1
plus its row number. These are exact integer checks for these inputs only.
For instance, `sum` subtracts the input length from the total and adds A1
and ROW(). Moving A1 inside SUM gives `inside`. The edit changes A1 from
1 to 2, leaving the entire input column untouched.

| Shapes | Aggregate expression, where R is the fixed range |
| --- | --- |
| sum, zero, leading-zero | SUM(R), SUM(R,0), SUM(0,R) |
| inside, leading-input | SUM(R,A1), SUM(A1,R) |
| split | SUM of the two adjacent halves as separate arguments |
| average, extra-one, averagea | AVERAGE(R), AVERAGE(R,1), AVERAGEA(R) |
| count, max, sumif | COUNT(R), MAX(R), SUMIF(R,1) |
| indirect, offset, index | SUM of the same range constructed three ways |

The sparse pairs use `subtotal9`, `subtotal109`, `aggregate0`, `aggregate4`
or `sparse`, each suffixed with `-aligned` or `-below`. Each file contains two
copies of the same sparse data, a 1 at each end and blanks in between.
Only the reference changes. The first copy starts at C1. The second starts
after the last reader and the end of the first copy. The operations are
SUBTOTAL with selector 9 or 109, AGGREGATE with function 9 and option 0 or 4,
and ordinary SUM. All rows are visible, and neither referenced area contains
a subtotal.

These workbooks use the existing [growth benchmark](../xtask-harness/src/bench_growth.rs#L1038)
with its `fan` answer check. DNA verifies all B cells after initial calculation,
full calculation, edit, reopening the saved cache and recalculating the saved
file. The raw `growth` object retains those worker metrics. Save time includes
writing the file. Excel checks the same B cells after warm-up, full calculation
and automatic edit. These probes omit navigation and restore. On Windows,
the growth worker now records cumulative private memory peaks before and
after first calculation, plus lifetime private and working set peaks through
the saved-file checks. These counters also apply to UNIQUE and slice tests.
Older builds only have the sampled memory limit for this worker. Use
`meta.json` to identify the checkout and binary separately.

### Changing the arrangement of blanks

Use the same `-Aggregate` command with a method and a gap layout. See
[measurements and full commands](GAPS.md). A run is a contiguous group
of blanks in the order the range is read, from left to right across each row.

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Aggregate -Shapes 'sum-g32,sum-g33,source-g32,source-g33' -Readers '32,128' -Inputs '256,1024' -Runs 3 -Excel
```

The source starts at C1. Column A has the same values and gaps before
the edit. B contains the readers. The `source` method sums A, including
the edited cell. All other methods read the range starting at C1 and add
A1 separately. The reader formulas subtract the expected constant and
add ROW() for the same checks as above. DNA must publish one result per
reader per calculation.

| Method | Expression or input |
| --- | --- |
| sum, source | SUM of the fixed range or the edited range |
| average, max, median, countblank | Corresponding function on the fixed range |
| countif, sumif | Criterion 1, which matches every number |
| filled | SUM with a literal zero in every gap |
| match, front | Exact MATCH of 2 at the end or 1 at the start of the same data |

Except in the MATCH pair the numbers are all 1 before the edit, with
zeros added only for `filled`.

| Layout | Where the gaps go |
| --- | --- |
| g1 through g64 | 64 blanks in G runs. Leave G − 1 isolated blanks at positions 2, 4, … and the rest together starting at 2G |
| tail32, tail33 | Reverse the g32 or g33 pattern |
| row32, row33 | Same sequence in one row, for sum and average |
| box32, box33 | Same sequence in a 16-column rectangle, for sum and average |
| packed, alternating | Half the inputs minus one are blank, either together after the first value or at every even position except the last |

Choose 4–8,192 readers and 130–65,536 input positions, with at most
8,388,608 reader × input pairs. A single row allows 16,382 inputs and
a rectangle needs a multiple of 16. The packed and alternating layouts
require even lengths and at most 1,048,576 pairs.

## UNIQUE with mixed numeric and text keys

See the [measurements and source explanation](UNIQUE.md). Use `-Unique`
with `-Distinct` for the number of distinct numeric IDs and `-Copies` for
the number of repetitions of the input block. The CSV columns `rows` and
`cols` record those axes. ID count ranges from 4 to 8,192. Copies range
from 1 to 64, with IDs² × copies capped at 67,108,864. The output is one
vertical spill regardless of the number of input columns.

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Unique -Shapes 'shadda,medial' -Distinct '512,2048,8192' -Copies 1 -Runs 3 -Excel
```

C:D holds an ID and a label per row. Each input block repeats IDs 1 to N.
Labels are B except for the last ID unless noted. The code uses literal
Unicode code points. These test names select the label or operation.

| Shape | Change |
| --- | --- |
| latin, shadda, medial | A, U+0651, U+FE7D |
| expanded, ligature | U+064E followed by U+0651, or U+FC60 |
| medial-first | U+FE7D on the first ID instead of the last |
| id-only | Keep U+FE7D on the sheet, pass only IDs to UNIQUE |
| text-shadda, text-medial | Put text first, then IDs |
| axis-shadda, axis-medial | Transpose, deduplicate by column, transpose the IDs back |
| once-shadda, once-medial | Return only rows seen exactly once, one copy required |
| paired-shadda, paired-medial, paired-expanded, paired-ligature, paired-distinct | Compare two spellings of the last label and check the group count, two copies required |

A tiny generated spill workbook supplies the dynamic array metadata. The
suite replaces the sheet data before either engine opens a measured file.
The regular variants project the numeric IDs from UNIQUE. The paired ones
encode the difference between actual and expected group counts in the
starting value of SEQUENCE. A1 is added to the result, then edited from
1 to 2. The same [fan checks](#repeated-totals-and-reference-placement)
apply. The raw growth record's `shape` and `formulas` describe the fan
oracle. Each measured workbook actually has one formula in B1 and the
runner requires one published anchor per phase. All N expected numbers
are checked in both engines. Excel also checks that B(N+1) is empty.

## Selecting one line from a sparse range

Use `-Slice` to vary output length N (4 to 8,192) and source width W
(2 to 8,192) independently. The suite caps N × W at 2,097,152 cells.
The runner records N as `rows` and W as `cols` in both orientations.
See [measurements and full commands](SLICE.md).

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Slice -Length '128,1024' -Width '8,1024' -Shapes 'choose,take,narrow,compact' -Runs 3 -Excel
```

The first column of the N × W range starting at C1 holds 1 through N.
The other columns are blank. Append `-last` to move the numbers and
selection to the last column. Append `-row` or `-row-last` to use the
first or last row of a W × N range. A single 1 outside the range marks
the selected line for FILTER and XLOOKUP. A second marker keeps the
far corner in the used area for all methods.

| Shape | How it returns the populated line |
| --- | --- |
| direct, index | Address the line directly or use INDEX with a zero axis |
| choose | CHOOSECOLS or CHOOSEROWS with 1 or −1 |
| choose-id, narrow | Apply the same selector to a one-line reference or to the result of TAKE |
| take, drop | Keep one line or drop W − 1 from the opposite end |
| filter, lookup | FILTER on the marker or use XLOOKUP to find it |
| compact, scan | TOCOL ignoring blanks, scanning by row or by column |
| rowpack | TOROW ignoring blanks |

Horizontal results are transposed before adding A1. Each sheet has one
formula. The runner applies the same publication and cell checks as UNIQUE.
The A1 edit changes every output value while leaving the source untouched.

## Looking up text identifiers in a shared table

Use `-Lookup` with `-Readers` (4–8,192 formulas) and `-Inputs` (4–16,384
table rows). The product is capped at 1,048,576. These axes appear as
`rows` and `cols` in the suite output. See [results and commands](LOOKUP.md).

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Lookup -Shapes 'match-plain,match-key,match-other,match-pipe' -Readers '16,64' -Inputs '64,256' -Runs 3 -Excel
```

Column C holds unique text IDs such as `Kz00001` and D holds three times
the row number. Column B searches this fixed table. Editing A1 from 1 to
2 changes each query from column E to F, the key one position later. The
formula converts the position or returned value to the expected `ROW()+A1`
by subtracting a fixed offset after dividing return values by three where
needed. The [fan checks](#repeated-totals-and-reference-placement) apply.
DNA also has to publish exactly one result per reader in each measured phase.

Names combine a method and a variation, for example `xmatch-headplain`.
`match`, `xmatch`, `vlookup` and `xlookup` use exact forward search.
`reverse` and `binary` use exact XMATCH with search mode −1 or 2.
`smaller` and `larger` use forward XMATCH with match mode −1 or 1.
Every query has an exact hit, including in these last two modes.

| Variation | Table and query |
| --- | --- |
| plain, pipe | Separator z or vertical bar, query the final two positions |
| headplain, head | Same separators, query the first two positions |
| manyplain, many | Same separators, stagger queries backwards from the end over half the table |
| key, other | Vertical bars only in the final two positions, or everywhere except those two |
| enter, leave | Only the new query key or only the old query key contains a vertical bar |
| one, quarter | Vertical bars only in row 1 or every fourth row before the final two positions |
| dash, brace, close, accent | Replace z with a hyphen, opening brace, closing brace or é |
| suffixplain, suffix | Move z or the vertical bar after the digits |

Only the first three pairs are available with `binary`, `smaller` and
`larger`. They keep the same prefix throughout the sorted table.

## Sliding references between formulas

Use `-Window` with N readers (`-Readers`, 4–4,096) and an initial width
M (`-Width`, 1–4,096). These are `rows` and `cols` in the runner output.
N × M is capped at 4,194,304. See [measurements and commands](WINDOW.md).

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Window -Shapes 'growing,sliding,extent,extent-literals' -Readers '64,256' -Width '64,256' -Runs 3 -Excel
```

Every workbook has M + N formulas in B and the same number of literal
row numbers in C. The M seed formulas compute A1 + ROW(). Each reader
also returns A1 plus its own row. The sliding range covers the M preceding
B cells. The fixed range covers the first M cells. The growing range
starts at B1 and ends just before the current row.

| Shape | What the reader does |
| --- | --- |
| direct, point | Add one to the preceding result directly or via INDEX of one cell |
| sliding, growing | Add one to INDEX of the last cell of the indicated range |
| first, fixed | Select the first cell of the sliding range or last cell of the fixed range and add the row distance |
| block2, block4, block8, block16, block64, block256 | Keep the start fixed for this many readers. Always select the preceding cell |
| literals | Select the last cell of the sliding range in C and add one and A1 |
| extent, extent-fixed, extent-literals | Use only ROWS of the range and subtract its known length |
| skipped, skipped-fixed, skipped-literals | Place SUM of the range in an unselected IF branch |
| reverse, reverse-direct, reverse-growing | Put the seeds last and subtract one from the following result using a forward range, one cell or a range ending at the last seed |
| indirect, relative | Construct the sliding range via INDIRECT in A1 or relative R1C1 notation and select its last cell |
| indirect-point, indirect-fixed | Use INDIRECT for the preceding cell or the fixed range |
| offset | Use OFFSET to construct the sliding range and select its last cell |
| rows-c, index-c, skip-c | Place four identical literal columns in C:F and reference C with ROWS, INDEX or the unselected SUM branch |

For the last group, change the suffix to `-d`, `-e` or `-f` to change
just the column letter in the reader formulas. B always holds the formulas.

The growth worker's optional `--edit-cycle` is required here. A1 changes
from 1 to 2, back to 1, then to 2 again without reopening the workbook.
Both engines check all M + N values after each change. DNA must publish
M + N results each time and pass both saved-file checks. The three DNA
`*_dispatch` timings are included in `edit`, `restore` and `reedit`
respectively. These cases omit navigation.

## Empty columns beside a growing range

```powershell
./tools/scale-suite/run.ps1 -Window -Readers 512 -Inputs 512 `
    -Shapes 'pad-blank-1024-from1025,pad-blank-1025-from1025,pad-blank-1025-from4097' `
    -Runs 3 -Excel -Out target/padding
```

See [measurements and commands](PADDING.md). These `-Window` shapes
place M seed formulas (`-Inputs`) in B followed by N independent readers
(`-Readers`). Every B result must equal its row number plus A1. All
other cells except A1 are empty. Each successive reader refers to a
rectangle one row taller, starting at height M−N+1 and ending at M.
The rectangle starts at B1 unless specified otherwise.

| Shape | Operation for width W |
| --- | --- |
| `pad-rows-W` | Add ROWS of the rectangle and subtract the expected height |
| `pad-skip-W` | Put SUM of the rectangle in an IF branch that never runs |
| `pad-first-W`, `pad-last-W` | INDEX the first or last seed in the rectangle and add the row distance |
| `pad-split-W` | Use separate ROWS calls on B and on the remaining columns |
| `pad-blank-W` | Start at C1 so ROWS sees only blank cells |

Append `-end` to keep the bottom at row M and move the top. A final
`-back` reverses the order of heights. Use `-fixed` for height M
throughout. For blank cases, instead of these suffixes use `-fromK`
for a different first column (A is 1), `-downK` to move the entire
rectangle down K rows or `-extraK` to add K rows at the bottom.

Use 4 ≤ N ≤ M ≤ 4,096 and N×M ≤ 4,194,304. W is 1 through 4,096
(at least 2 for split). K is 1 through 9,999 (at least 3 for from).
The suite checks all M + N outputs and DNA publication counts through
the edit cycle and checks the DNA save and reopen results.

## Blocked spills and linked arrays

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Wave -Shapes 'error,denied3,denied3-flip' -Depth 1 -Chains '128,512' -Runs 3 -Excel
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Wave -Shapes 'anchor,tail,tail-up,blocked-tail-up' -Depth '8,32,128' -Chains '1,4' -Runs 3 -Excel
```

Each of the `-Chains` groups occupies `-Depth` rows. Use depth 1 for
independent rows. Defaults are depths 8, 32 and 64 with 1 and 4 groups.
Use 1–256 rows per group, 1–4,096 groups, 4–4,096 rows in total and
depth × total rows ≤ 131,072. The saved rows and cols fields mean depth
and group count here.

Each row has a formula in C, a potential spill cell in D and a
literal 99 in E. A1 goes from 1 to 2, back to 1, then to 2 again. The
first state depends on the shape. In the second state C returns 2,
optionally spilling another 2 into D. Append `-flip` to swap states.

| Shape | First state | Second state | Signal |
| --- | --- | --- | --- |
| scalar, error | 1 or #N/A respectively | Single cell | A1 |
| denied3, denied4, denied64, denied256 | #SPILL! at the specified request width | Single cell | A1 |
| one, quarter, half, last, even | First row, first quarter, first half, last half or even rows request three cells. Others return #N/A | Single cell | A1 |
| independent, anchor, tail, hash | 1 with D blank | Two cells | See below |
| fixed-anchor, fixed-tail | Two ones | Two cells | See below |
| blocked-independent, blocked-anchor, blocked-tail | #SPILL! from a three-cell request | Two cells | See below |

For `error`, `one`, `quarter`, `half`, `last` and `even`, the optional
`plain-` and `marked-` prefixes replace the non-blocked formulas with
the same scalar expression returning #N/A or 2. Only `marked-` gives
those formulas dynamic array metadata. These pairs omit `-flip`.

The first formula in each group reads A1. The others read A1
(`independent`), the preceding C (`anchor`), the preceding D (`tail`)
or the column count of the preceding C# (`hash`). Append `-up` before
any `-flip` to run these groups from bottom to top.

Each B formula uses only its own C and D to encode the observed state.
It checks blank tails, both values of a two-cell result and the expected
error type as applicable. Both engines must see the row number plus the
current input in every B cell after every phase. DNA must publish two
formulas per row each time and pass the saved-file checks. These cases
use the same edit cycle and timing conventions as the window tests.
See [the measurements and full commands](WAVE.md).

## Filtering wide records

```powershell
./tools/scale-suite/run.ps1 -Rank -Readers '8,16,32,64' -Inputs 128 -Shapes 'screen-rows-fields-spill1,screen-rows-none-spill1,screen-rows-memo-spill1,screen-rows-pulse-spill1' -Runs 3 -Excel
```

Use `screen-<axis>-<method>-<source>`. The N fields (`-Readers`) of each
of M records (`-Inputs`) run across a row for `rows` or down a column
for `cols`. The first record has IDs 1 to N. Each subsequent record
adds N. The mask has 1 at the start, 2 at the end and blanks in between.
B1 spills N checked values, each its row plus A1 throughout 1 → 2 → 1 → 2.

| Source | Data in the rectangle starting at D2 |
| --- | --- |
| ends | Only the first and last records |
| fillP | Both ends plus the next P records after the first, 1 ≤ P < M − 2 |
| full | All M records as numbers |
| away | Same as ends with the interior records moved outside the reference. The used extent is unchanged |
| spillK | K equal SEQUENCE spills, each generating M/K records with A1 already added |

For literal sources the output formula adds A1. The spill sources change
with A1 and supply the addition themselves.

| Method | How the first record is obtained |
| --- | --- |
| first, last, flip | FILTER for mask value 1, 2 or A1. Subtract the last record's offset when needed |
| miss | FILTER for absent value 3, returning the first record via the fallback argument |
| copy, hash, sort | Like first, with zero added to the source, a spill reference, or a final ascending SORT |
| index, direct | INDEX of the first record or a direct reference to that record |
| fields, none | MAP over field numbers, using INDEX on first or miss inside each call |
| pulse, reverse | Alternate fields and none according to A1. Pulse matches on 1 and reverse matches on 2 |
| memo, narrow | Bind the filtered result once in LET, or use INDEX to narrow the input to one field before filtering |
| points, project | MAP with INDEX directly on the data, or INDEX on one filtered result with a vector of positions |
| via, plus | Like fields, with a spill reference or zero added to the source inside MAP |
| bind, hold | Like fields, with LET binding the entire reference or the reference plus zero outside MAP |
| fresh, built | Reconstruct the source from D2 with SEQUENCE inside MAP or once in LET before MAP |

Use `spill1` for hash, via, fresh and built. K must divide M and be
at most 128. Use N and M from 4 to 4,096. Limit N × M to 262,144
for ends and spills or 65,536 otherwise. For methods using MAP and
for project, also limit N × N × M to 524,288.
See [results and commands](SCREEN.md).

## Sorting with calculated keys

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Rank -Length 128 -Group '8,32,128' -Shapes 'second,second-direct,second-ref,second-static' -Runs 3 -Excel
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Rank -Length 128 -Group '1,2,3' -Shapes 'indirect-array-calc,indirect-array-one-calc,array-calc' -Runs 3 -Excel
```

One dynamic formula in B1 must spill the consecutive integers 1 to N
plus A1. The edit cycle goes from 1 to 2 to 1 to 2. Both engines
verify the entire column of N outputs after each phase. Excel checks
the next cell is blank. DNA checks the number of published results,
the saved cache and the reopened calculation. Compare the first
calculation separately from the warmed one. See [measurements and
reproduction commands](RANK.md).

`-Length` is N and `-Group` is K (rows and cols in the raw data).
Use 4 ≤ N ≤ 256 and 1 ≤ K ≤ N. Defaults are lengths 64, 128 and 256,
K of 16 and 64, and shapes second, second-ref, second-direct and
second-static. Two sets of shapes vary different quantities.

### Number of calculated keys

The first K cells in E are formulas returning the row number plus
zero times A1. The rest are literal row numbers. C holds the IDs
1 to N, and D is all ones. R below means `INDIRECT("E1:EN")` with
N replaced by the last row. Each result also adds A1.

| Shape | Expression or comparison |
| --- | --- |
| read, plus, direct-plus | R, R+0 or the literal range reference plus zero |
| material, sort-plus | SORT of R or R+0 |
| filter, filter-plus | FILTER of R or R+0, keeping all positive IDs |
| sum-plus | Add SUM of R+0 to the IDs and subtract the expected sum |
| sort-key, second, third-key | SORTBY on R+0 after zero, one or two constant keys |
| second-ref, second-offset, second-direct | Change second to R alone, OFFSET plus zero or the direct range plus zero |
| second-static | Add zero times SUM of the direct range to second |
| second-last | As second, with the last K rows calculated |
| pre-first, pre-last, pre-rows | Add zero times E1, the last E cell or ROWS of E1 through EN to second |
| pre-at | Calculate all N keys, then vary which E row K appears in the zero term of the formula |
| pre-dead, pre-other | Include SUM of the E range in an unselected IF branch or add zero times SUM of C |
| distinct, distinct-plus, distinct-direct, distinct-static | UNIQUE of R, R+0, the direct range plus zero, or R+0 with a separate zero times SUM of E |
| swap, fixed, swap-offset, fixed-offset | Use E or F as the second key, switching columns on each edit or always using E, via INDIRECT or OFFSET |

The two-column cases put K formulas in each key column. In the
switching cases the unused column negates the first K IDs, so a stale
choice changes the order for K ≥ 2.

### Number of tied IDs

In these shapes K is the size of each group of tied IDs. C contains
IDs from N down to 1. D contains their group numbers and E duplicates
the IDs. SORTBY uses D first and E to break ties unless specified.

| Shape | Keys |
| --- | --- |
| by, array | E as a reference or E+0 as an array after D |
| indirect, indirect-array, offset | E via INDIRECT, INDIRECT plus zero or OFFSET after D |
| single, indirect-single, offset-single | E as the sole key, directly or via INDIRECT or OFFSET |
| third, both | Repeat D, then use E. For both, add zero to the last two keys |
| switch, switch-array | Switch the primary key between D and C. The secondary key is E or E+0 |
| sort | SORT of C alone |

Optional suffixes in order are `-asc` or `-zip` for ascending or
alternating low and high IDs, `-one` to group only the lowest K IDs,
then `-calc` for N calculated E keys. Where E is used, the calculated
variant reverses both the sign of E and the sort direction on each
edit. Literal-key cases allow N up to 16,384.

## Shared ranges and changing spills

```powershell
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Interleave -Readers '32,128' -Inputs '1024,8192' -Shapes 'sum-side,sum-halfway,sum-below' -Runs 3 -Excel
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Interleave -Readers 128 -Inputs 4096 -Shapes 'match-1,match-2,match-3,match-all' -Runs 3 -Excel
```

N readers use the same M literal integers 1 through M in G. Dynamic
arrays in C can expand into D or E. None can reach G. Changing A1
from 1 to 2 to 1 to 2 changes the values of the arrays and normally
switches their width from one to two columns and back. Every B result
must equal its row number plus A1. Each query checks its expected
answer. Spill checks cover C and the values or blanks in the tail.
DNA must publish all formulas each time and pass the saved-file checks.
These cases use the window edit cycle without navigation.
See [measurements and commands](INTERLEAVE.md).

Use `-Readers` for N (4–1,024) and `-Inputs` for M (4–32,768),
with N × M ≤ 4,194,304. Defaults are 16, 64 and 256 readers,
256 and 4,096 inputs, and shapes sum-1, sum-all, match-1 and match-all.

Choose a shape as `method-layout` with one optional suffix.

| Method | What the B reader checks |
| --- | --- |
| sum, zero | SUM of G, with an extra zero argument in zero |
| match, xmatch, lookup | Exact MATCH, XMATCH or VLOOKUP for M, at the end |
| front, index | Exact MATCH for 1 at the start or INDEX of element M |
| countif | Exactly one occurrence of M |

| Layout | Calculation order and checks |
| --- | --- |
| side, halfway, below | Independent readers in B1 through BN. Start the arrays in C at row 1, after half the readers, or after all readers. Another N formulas below the readers check the arrays. |
| free | Each reader also checks the array on its own row. No dependencies between rows. |
| 1, 2, 3, 4, 8, 16, 32, 64, all | Each reader checks its own array. Zero times the previous result creates a chain. Each block calculates its C formulas first, then its B formulas. The final block may be shorter. |

| Suffix | Change |
| --- | --- |
| -fixed, -scalar | Keep width at two or one throughout |
| -shrink, -resize | Switch from two columns to one or from two to three |
| -local, -remote | Duplicate G on a second sheet. Read the original or the copy |
| -every2, -every4, -every8, -every16, -every32 | Only every kth array changes width, starting at row one of the array group |
| -pack2, -pack4, -pack8 | Change the same number of widths as every k, starting with consecutive anchors |
| -height2, -height3, -height4, -height8, -height16, -height32, -height64, -heightAll | For side, halfway and below only, use taller arrays for the same N output rows. The last array may be shorter. |

## Whole-row and whole-column dependencies

```powershell
./tools/scale-suite/run.ps1 -Span -Active '128,512,2048' -Passive '64,256,1024' -Shapes 'row-sum,row-sum-after,row-rect' -Excel
```

Each of N active formulas reads A1 and adds its index. B1 through BN
read these formulas. P independent reports in F each return seven.
The last B also requires exactly P sevens via COUNTIF. Both engines
check all N results after calculation and each write (1 → 2 → 1 → 2).
DNA must publish 2N + P formulas initially and on full calculation,
then 2N per write. Use 4–8192 active formulas and 1–4096 passive
reports with N × P at most 8,388,608.

Prefix each shape with `row-` or `col-`. Two matching bands of sevens
lie on opposite sides of the active formulas. Reports read the earlier
band by default. For `sum`, `rect`, `fixed`, `single`, `stable`, `offset` and `switch`,
append `-after` to read the later band instead.

| Shape | Change |
| --- | --- |
| sum | SUM of one whole row or column per report |
| rect, point | SUM of the same cells written as a rectangle, or of just the populated cell |
| skip, size, plain | SUM in an untaken IF branch, seven times ROWS or COLUMNS of the span, or constant arithmetic |
| quarter, half | Only the first quarter or half of reports read earlier spans, rounded down |
| same, group4, group16 | All reports share a span, or each successive group of 4 or 16 shares one |
| fixed, switch | As sum, with each active formula checking INDIRECT against A1 throughout, or switching between A1 and blank A2 on each write |
| stable, single | As fixed or switch respectively, with only the first active formula using INDIRECT |
| offset | Only the first active formula checks A1 through OFFSET with zero displacement |

## Sparse SUMPRODUCT

```powershell
./tools/scale-suite/run.ps1 -Criteria -Readers '4,16' -Inputs '512,2048,8192' -Shapes 'product-pack-k64,product-group8-k64,product-spread-k64,product-stack-k64,product-repeat-k64' -Excel
```

Each of N readers in column B adds its row number to SUMPRODUCT over
K data ranges and one mask. Each range is a column of M + 1 cells.
A1 is the only number in the mask and cycles through 1 → 2 → 1 → 2.
All data ranges start with 1, so the exact answer in each row must be
its row number plus A1. A separate value in column ZZ holds the used
extent fixed at each size.

Use `product-<layout>-k<K>[-last][-zero|-text]`. M counts extra occupied
cells below row one, across the data columns. The default fills them with
ones. Use `-zero` for numeric zeros or `-text` for literal x. The mask
comes first unless `-last` moves it to the end.

| Layout | Where the M cells go |
| --- | --- |
| pack | The same M/K rows in each of K columns |
| groupG | G groups of K/G columns, each group in its own M/K rows |
| spread | Disjoint blocks of M/K rows, one per column |
| stack | All M in column C, other ranges have only their first value |
| repeat | Same as stack, with D reused for all K − 1 ranges after C |

Use 4–4096 readers, 4–32768 inputs and 2–254 data ranges. K must
divide M. For `groupG`, G must divide K and be between 2 and K − 1.
Keep N × M at most 4,194,304 and N × M × K at most 16,777,216.
See [measurements and commands](PRODUCT.md).

## Conditional aggregation and distinct values

```powershell
./tools/scale-suite/run.ps1 -Criteria -Readers '16,64,256' -Inputs '128,512,2048' -Shapes 'counts-miss,counts-miss-k1,counts-wild,counts-wild-k1' -Excel
```

Each B formula checks a conditional aggregate over M input rows. All N
answers must equal the row number plus A1 throughout the edit cycle
(1 → 2 → 1 → 2). Use 4–4096 readers and 4–32768 inputs with N × M at
most 4,194,304. C holds one 1 followed by twos. D holds fixed-width
IDs starting at `item00001x`. E holds amounts starting at 7. The columns
are dense. At most the first row can satisfy all conditions.

Use `count`, `sum` or `mean` for COUNTIF, SUMIF or AVERAGEIF. Add
`s` for COUNTIFS, SUMIFS or AVERAGEIFS. Add one of these suffixes.

| Suffix | Criteria |
| --- | --- |
| -eq, -lt, -ne | Test C for 1, `<2` or `<>2` |
| -flip | Use 1 when A1 is 1 and `<>2` when A1 is 2 |

For the plural forms only, use one of the following in place of the
suffix above. The default pair tests C for 1 and D for `item*x`.

| Suffix | Change from the default pair |
| --- | --- |
| -wild, -reverse | Default pair in original or reversed order |
| -negative | Use `<>2` in C |
| -exact, -number | Test for the first ID in D or for a positive amount in E instead of the pattern |
| -none, -miss | Test C for 3, which never occurs. Only miss includes the D pattern |
| -four, -eight | As miss, with four or eight wildcard tests in total on D |
| -numeric, -text | As miss, with the number 1 or the word absent as the D criterion |
| -change, -pattern | Switch the C test to 3 or the D pattern to `missing*x` when A1 is 2 |

The last four rows in this table require COUNTIFS or SUMIFS since an
empty set has no average. For every pair except `-number`, append
`-k1` to give every row the same ID. For wild, reverse, negative,
exact and eight, also try `-k4`, `-k16`, `-k64`, `-k256` or `-k1024`. The IDs cycle
after that many rows. Without a limit every ID is distinct.

## GROUPBY and PIVOTBY

```powershell
./tools/scale-suite/run.ps1 -Grouping -Distinct '64,256,1024' -Extra '0,512,4096' -Shapes 'sum-first,sum-last,sum-switch' -Excel
```

Use N = 4–4096 distinct keys and M = 0–65536 extra rows with N × (N + M)
at most 16,777,216. The CSV fields rows and cols carry N and M. Growth
from zero extra rows has a timing ratio and no size exponent.

The first N input rows introduce each key once. The next M repeat key 1.
For SUM, the first amount for that key is 1 − M, then each extra row
contributes 1. All other amounts equal their key. The formula in B1
extracts sorted totals and adds A1. Both engines check every output for
its row number plus A1 after calculations and each edit (1 → 2 → 1 → 2).
DNA must publish one anchor. Excel also checks the first cell below B.

| Prefix | Operation |
| --- | --- |
| sum, text | GROUPBY with SUM on numeric keys or fixed-width labels |
| max | GROUPBY with MAX. All amounts equal their key |
| pair, prefix | GROUPBY with two fields. Put a constant field after or before the numeric key |
| pivot, across | PIVOTBY with the keys on rows or columns and a constant on the other axis. Remove headers and return a vertical result |
| unique | SORT of UNIQUE on the numeric keys alone. This control omits the aggregation |

For each prefix, add `-first`, `-second`, `-quarter`, `-half` or `-last`.
Swap the first record with the record at that position in the first N
(rounded up). All subsequent repeats are unchanged.

* `sum-switch`, `text-switch`, `pivot-switch` include one extra candidate
  for key 1 just after the first N. A filter admits only one candidate.
  Changing A1 from 1 to 2 makes key 1 appear last among distinct keys
  and adds 10,000 to its total. The formula subtracts this exact change
  from just the first output before adding A1.
* `sum-toggle`, `pivot-toggle`, `across-toggle` keep key 1 first. They
  start with amounts equal to the keys. A1 = 2 includes the M repeats
  and A1 = 1 excludes them. The formula removes the expected increase
  of M from just the first output when included.

## Repeated use of defined names

```powershell
./tools/scale-suite/run.ps1 -Names -Readers '4,16' -Levels '4,7,10' -Shapes 'guard,local,split,shared,cells-guard' -Excel
```

N readers use a chain of D workbook names above `Step_0`, which is
`Sheet1!$A$1+0`. Start small. N must be 4–2048, D must be 1–16 and
N × 2^D must be at most 262,144. The CSV uses rows for readers and
cols for levels.

Each level returns 1 for A1 = 1, or its level number plus 2 for A1 = 2.
A1 goes from 1 to 2 to 1 to 2. Column B removes the expected increase
of D when A1 = 2 and adds the row number. All N cells must equal their
row plus A1 after every calculation. Below, P means the preceding name
and X means the absolute reference to A1.

| Shape | Definition or layout |
| --- | --- |
| guard | `IF(P=1,1,P+1)` |
| input | `IF(X=1,1,P+1)` |
| local | `LET(term,P,IF(term=1,1,term+1))` |
| split, shared, atK | As guard, with C1 holding the middle level rounded down, the last level or level K (0 through D). Later uses of that level read C1 |
| chain | `P+(X-1)` |
| branch, choose | `IF(X=1,P,P+1)` or `CHOOSE(X,P,P+1)` |
| lazy | `IF(X=1,P,X+level)` |
| both, let | `MIN(P,P)+(X-1)` directly or using one LET binding for P |
| gated | `MIN(P,IF(X=1,1000,P))+(X-1)` |
| cells-guard, cells-branch, cells-both, cells-gated | Same expressions in C1 through C(D+1). The workbook keeps the equivalent names unused |

The array shapes below use guard definitions and one anchor. Each adds
a check of the final name to SEQUENCE and A1. An incorrect result adds
1,000. The harness checks all N spill values and Excel also checks the
first cell below the spill.

| Shape | Where the check runs |
| --- | --- |
| vector | Once alongside SEQUENCE |
| map | Inside the MAP lambda on each element |
| capture | Once in LET, then the MAP lambda uses the bound value |

## Tracking names read through INDIRECT

```powershell
./tools/scale-suite/run.ps1 -Names -Readers '256,1024,2048,4096' -Inputs 4096 -Shapes 'trace-empty,trace-empty-b128,trace-keys,trace-miss,trace-address' -Runs 3 -Excel
```

For `trace-*`, N (`-Readers`) counts outputs and M (`-Inputs`) counts
possible keys. Column C holds 1 through M. Workbook names start at
Key_10001 and refer to the corresponding cells in order. Bad_ names
are absent. The usual key number cycles from 1 through M. Each
lookup subtracts its expected value, using −1 for a caught error.
The result in B must be its row number plus A1 through 1 → 2 → 1 → 2.

| After `trace-` | What each output looks up |
| --- | --- |
| keys, alias | Key_ names via INDIRECT. For alias all names point to C1 |
| address, index | The corresponding C cells via INDIRECT or INDEX |
| miss, empty | Bad_ names with IFERROR. Empty removes all definitions and C cells |
| early, late | As miss, but after one pass repeat key 1 or M |
| flip, flop | As early or late, reversing just the first M lookups when A1 is 2 |
| found | As flip with Key_ names and no error handling |
| pulse, reverse | As miss when A1 is 1 or 2 respectively. Otherwise repeat the first missing name |
| switch | Look up Key_ names at 1 and Bad_ names at 2 |
| rotate | As keys, starting one position later when A1 is 2 |
| first, last | Always ask INDIRECT for the first or last defined name |
| direct, bare | Directly reference the last defined name or C1 |

The default is a single MAP spill. Append `-rows` for N separate
scalar formulas. For keys, alias, address, miss and empty, append
`-bK` to split the same N lookups into spills of up to K rows.
Use K = 2, 8, 32, 128, 512, 2048 or 4096. N must be 4–8192 and
M must be 1–8192. K cannot exceed N. Use at most 256 spills.
See [measurements and reproduction commands](TRACE.md).

## Many searches in one spill

```powershell
./tools/scale-suite/run.ps1 -Gather -Length '64,256,1024' -Inputs '256,1024,4096' -Shapes 'match-ref,match-array,binary-ref,binary-array' -Excel
```

N lookups in one B1 spill search a table of M sorted even numbers
starting at 2 in C1. Use 4–8192 lookups and 4–32768 inputs, with N × M
at most 8,388,608. The CSV records N as rows and M as cols. See
[measurements and reproduction commands](GATHER.md).

Choose a method and a source, then optional suffixes. For example,
`smaller-range-edge-vector` requests an array of XMATCH results near the
start of a sheet range using exact or next smaller matching.

| Method | Operation |
| --- | --- |
| match, exact | MATCH with match type 1 or 0 |
| lookup, vertical | LOOKUP or approximate VLOOKUP on the one column |
| binary, floor | XMATCH with binary search and match mode 0 or −1 |
| forward, reverse | Exact XMATCH from the start or end |
| smaller, larger, last | XMATCH with match mode −1, 1 or −1 respectively. Only last searches backwards |
| switch, mode | Forward XMATCH with match mode 1 − A1, switching between exact and exact or next smaller |
| gap, gapbinary | Ask for one more than the expected even key, using match mode −1 with forward or binary search |
| toggle | Forward XMATCH with match mode −1. Ask for the expected key at A1 = 1 and one more at A1 = 2 |
| return, find, prefer | XLOOKUP returning from the same column. Binary exact, forward exact or forward exact or next smaller |
| index | INDEX using the expected position |

The `range` source is C1 through CM. The other three bind the table
once with LET. Use `ref` for that same range, `array` for the range plus
zero or `generated` for twice SEQUENCE(M). All files keep column C.

* For output i counted from 1, take MOD(i − 1, M − 1) plus A1 as the
  desired position. Append `-edge` to use a period of two instead.
  Reverse and last count from the end. Mode, gap, gapbinary and toggle
  use a fixed 1 in place of A1 for the position.
* MAP issues one query per item of SEQUENCE(N). Append `-vector`
  last to pass all queries directly as one array instead.
* Each result adds the value found (twice the position for MATCH
  and XMATCH) and subtracts the expected even number. The entire spill
  must equal i + A1 after calculation and each write (1 → 2 → 1 → 2).
  DNA checks one published anchor and the saved and reopened results.
  Excel checks the next cell below the spill is empty.

## Histograms and bin counts

```powershell
./tools/scale-suite/run.ps1 -Histogram -Bins '128,512,2048' -Inputs '128,512,2048' -Shapes 'cycle,count,cycle-k16,count-k16,first,count-first' -Excel
```

Use N = 3–32,768 bins and M = 1–65,536 observations. The CSV records
N as rows and M as cols. Limit N × M to 268,435,456 for FREQUENCY,
4,194,304 for MAP and 16,777,216 for the other counters below.
See [measurements and commands](HISTOGRAM.md).

One formula in B1 spills N counts and one overflow count. A holds
the observations, C the boundaries 1 through N and an extra N + 1
for the alternative counters. A1 changes from 1 to 2, back to 1,
then to 2 again. D holds the expected initial counts and E their
expected changes. The generator counts the integer observations and
assigns them to the first occurrence of the smallest qualifying boundary.
Each output adds its row and A1 and subtracts the expected count. Both
engines check all N + 1 exact results after calculation and each edit.
DNA checks one published formula and the saved and reopened results.
Excel also checks the first cell beyond the spill.

| FREQUENCY shape | Observations and boundaries |
| --- | --- |
| cycle | Repeat 1 through N, truncating the last block |
| first, last, above | After A1, fill with 1, N or N + 1 respectively |
| sorted | Start observation i at 1 + floor((i − 1) × N / M) |
| fixed | Put the cycle in A2 down, outside the edit |
| generated | Generate both arrays with SEQUENCE. Changing A1 to 2 raises every observation by one |
| boundary, move | Swap A and C. Change the first boundary, leaving the rest at 3 through N + 1. Cycle observations from 2 through N + 1 or use all twos |
| compact | For the same data as cycle-one, run FREQUENCY with only the maximum boundary and insert zeros between its two counts |

For cycle, first, last, above and sorted, append `-down` for descending
boundaries, `-zigzag` for alternating low and high boundaries,
`-pairs` for 1, 1, 2, 2, … or `-one` for all ones.

The alternative counters use the cycle with ascending boundaries.
They count occurrences of each integer including N + 1. Append
`-first`, `-last`, `-sorted` or `-fixed` for the corresponding inputs.

| Counter | Calculation |
| --- | --- |
| count, counts | COUNTIF or COUNTIFS with the entire column of criteria |
| sequence, array | COUNTIF with SEQUENCE or the criteria range plus zero |
| map | MAP over the criteria, calling COUNTIF once per item |
| sum | SUMIF divided by each positive criterion |

For cycle and count, append `-k4`, `-k16`, `-k64`, `-k256`, `-k1024`,
`-k2048` or `-k4096` to shorten the cycle to that number of distinct
inputs before the edit. The period cannot exceed N. A series shorter
than the period ends before all those values appear.

## Shared ranges in single-cell arrays

```powershell
./tools/scale-suite/run.ps1 -Roles -Readers '16,64,256' -Inputs '256,1024,4096' -Shapes 'twice-plain,twice-marked,reverse-plain,reverse-marked' -Excel
```

[Measurements and reproductions](ROLES.md) · [Workbook generator](roles.ps1)

Use N readers (4–4,096) and M inputs (4–65,536), with N × M at
most 4,194,304. Every workbook has N separate formulas in B and
M numbers in each of A and C. Change A1 from 1 to 2, restore 1
and repeat the change. Every B row i must equal i + A1 after each
calculation. DNA checks N publications and saved results. Excel also
checks that the cell below the last result stays blank.

Pick a method and a suffix. For example, `sum-plain` and `sum-marked`
have identical formula text. Only the XML tags on the B cells differ.

| Suffix | Formula storage |
| --- | --- |
| plain | Ordinary formulas |
| marked | Every formula has a one-cell array reference and dynamic array metadata |
| legacy | Same one-cell array references without the metadata index on the cell |
| one, quarter, half | Mark just the first cell, first quarter or first half. Round down |
| tail | Mark the cells after the first half |

| Method | Work before adding the row number and adjusting the result to match A1 |
| --- | --- |
| point | Direct reference to A1 |
| sum, average, max | Reduce A, initially all ones. Round the average times M to the nearest integer |
| sequence | Add SEQUENCE(1) to the sum over A |
| countif, sumif | Count or sum the twos in A |
| fixed | Sum C, all ones except for a final 2 |
| head, match, binary | Find the first 1 or the last cell's 2 with exact MATCH, or use approximate MATCH for 2 |
| single | Exact MATCH for M in C containing 1 through M |
| twice, reverse | Exact MATCH for 1 then M on that same table, or swap the two terms |
| jump, lead | Search for 1 and a key that moves from 1 to M. Normalize the moving position to 0 or 1. Put the moving lookup second or first |
| back | Like jump, but the key starts at M and moves to 1. Reverse the normalization |

For `twice` and `reverse` with `plain`, `marked` or `legacy`, append
`-kK` to hold the search positions fixed with K distinct keys, from
2 through M. For example, `twice-marked-k128` keeps 1 through 127
at the start and M at the end. It fills the intervening cells with 1.

## Order statistics in a spill

```powershell
./tools/scale-suite/run.ps1 -OrderStats -Readers '8,32,128' -Inputs '513,2049,8193' -Shapes 'small-shuffled-vector,large-shuffled-vector,sort-shuffled-vector,index-shuffled-vector' -Excel
```

[Results and controls](ORDER.md) · [Workbook generator](order.ps1)

N requests in B select positions in a list of M numbers in C.
The default query asks for positions 1 through N, then 2 through
N + 1 when A1 changes from 1 to 2. It adds one to each selected
number so B at row i must equal i + A1. Restore 1 and repeat the
edit. The suite checks every result, including the saved workbook
on DNA and the first blank below the output in Excel.

Choose 2–4,096 requests, N < M ≤ 65,537 and N × M ≤ 4,200,000.
For `sort-*-map`, keep N × M at or below 262,144. Use
`method-order-variant` for each shape.

| Method | How to get position k |
| --- | --- |
| small, aggregate | SMALL or AGGREGATE with function 15 and option 4 |
| large | Subtract the k-th largest from M + 1 |
| percent, exclusive | PERCENTILE at (k − 1)/(M − 1) or PERCENTILE.EXC at k/(M + 1). Use a power of two for the denominator to make the fraction exact |
| rank, equal, average | Ascending RANK, RANK.EQ or RANK.AVG of k in the permutation |
| binary | Exact XMATCH with binary search in SORT(C). The inputs are distinct, so the position equals the ascending rank |
| sort, index | INDEX into SORT(C) or into D, a copy already in ascending order |

C holds 1 through M in one of six orders. Use `shuffled` for a
repeatable permutation, `ascending` or `descending` for monotone data,
`swap` to exchange one adjacent pair in the middle, `pairs` to exchange
all adjacent pairs or `rotate` to move 1 to the end.

| Variant | What changes |
| --- | --- |
| vector | One spill with SEQUENCE as the positions |
| head, middle, tail | Repeat position 1, floor(M/2) or M − 1 across the vector, then advance by one. Adjust each result for its output row |
| once, cycle | Ask for the first position once and broadcast the answer, or alternate positions 1 and 2. Both advance by one |
| cells, map | Separate ordinary formulas or MAP over SEQUENCE. The cells variant excludes sort |
| cached | For sort, use LET to sort once outside MAP |
| array | Add zero to C to pass values instead of a reference |
| shift | Add A1 to every value before selecting fixed positions. Adjust the LARGE complement accordingly |
| edit | Use A1 and the remaining values 3 through M + 1 in A. Check the changing minimum directly and adjust the other rows by A1 − 1. LARGE uses positions M downwards |

The last three variants exclude the rank methods, binary and index.
Binary also excludes map and cells. Each workbook has
one formula unless the variant is cells, which publishes N results
from N formulas.

## Conditional chains and totals

```powershell
./tools/scale-suite/run.ps1 -Branches -Depth '128,512,1024' -Chains 1 -Shapes 'sum-before-forward,sum-before-straight,sum-after-forward' -Excel
./tools/scale-suite/run.ps1 -Branches -Depth '64,256' -Chains '1,4' -Shapes 'line-up,loop-up,flip-down,flip-up' -Excel
```

[Results and controls](BRANCHES.md) · [Workbook generator](branches.ps1)

The fixtures contain ordinary formulas in B. A1 starts at 1, changes
to 2, returns to 1 and changes to 2 again. Every B row i must equal
i + A1 after each calculation. This includes the totals, which subtract
known offsets. All selected paths are acyclic throughout these edits.
Some unused paths refer back to the total or to the opposite neighbor.
The suite checks values and publication counts, saved results in DNA
and the first blank below the outputs in Excel.

### Totals and source rows

For `operation-position-link`, depth D counts source rows and chains
N counts summaries. There are D + N formulas. Use 3–8,192 sources and
1–4,096 summaries, subject to D × N ≤ 1,048,576 and D² × N ≤ 8,388,608.
Use `before` to put the summaries above the sources and `after` to put
them below.

| Operation | Read from the source range |
| --- | --- |
| sum, average, max | SUM, AVERAGE or MAX |
| count | COUNTIF of the initial minimum, which disappears on edit |
| first, last | INDEX of the first or last cell |
| point, size | Direct reference to the last cell, or ROWS with A1 added separately |

The default source is `IF($A$1=3,unused,ROW()+$A$1)`.
The link chooses the unused expression and any chain between sources.

| Link | What changes |
| --- | --- |
| open | All sources independent. Unused expression is zero |
| all, one, edge | Reference the sum of the summaries in all sources, just the first, or just the last |
| star, early, late, even | Reference the first summary in every source, the first half rounded up, the remaining half, or the even-numbered sources |
| straight, reverse | Start at the first or last source and get each subsequent result from the previous result. No reference to a summary |
| forward, backward | Same chains, with an unused reference to the first summary at the starting end |
| switch, switchback | Change direction on each edit. Start with a downward or upward chain respectively. The first source has an unused reference to the first summary |
| switchopen | Like switch with that reference replaced by zero |

For straight, reverse, forward and backward, append `-plain` to drop
all IFs except the starting one. For forward, append `-mid` or `-end`
to move the unused link to the middle or last source. Alternatively
use `-constant`, `-choose`, `-iferror` or `-indirect` for IF with a
literal zero condition, CHOOSE with a fixed index, an unused IFERROR
fallback or an unselected INDIRECT.

The `forward-span` variant uses plain steps and gives just the
first source an unused SUM of all N summaries. Use `forward-span1`,
`forward-span2`, `forward-span4`, `forward-span8`, `forward-span16`,
`forward-span32` or `forward-span64` to reference that many summaries
from the start. The number cannot exceed N.

### Chains without totals

Use `kind-down` or `kind-up` for N chains of depth D starting at the
top or bottom. D is 2–8,192, N is 1–4,096 and D × N is 4–16,384.
Append `-stride` to interleave the chains one row at a time.

| Kind | Structure |
| --- | --- |
| line, guard | One-way chain, plain or with an unused fallback independent of B |
| ring | The starting cell has an unused reference to the final cell |
| loop | Each unused branch points to the opposite neighbor where present |
| pair, split | Like loop with every other return link removed, or just the middle one removed |
| flip | Like loop with the other direction selected when A1 is 2 |
| flat | Keep the unused neighbor but calculate every selected result directly from A1 and ROW |

## Unions and intersections

[Measurements and commands](AREAS.md) · [Workbook generator](areas.ps1)

```powershell
./tools/scale-suite/run.ps1 -Areas -Shapes 'direct-inline,pick-inline,areas-inline,areas-inline-tree' -Readers '4,16' -Inputs '64,256' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Areas -Shapes 'cross-one-size,group-one-size' -Readers 4 -Inputs '8,16,32' -Runs 3 -Excel
```

N readers in B return their row number plus A1. Each formula subtracts
a known offset or checks an expected result. Verify all N values at
each calculation and after changing A1 from 1 to 2, back to 1 and
again to 2. DNA checks N publications and the saved workbook. Excel
also checks for a blank immediately below the results.

### Lists of references

A contains row numbers through 2M, with A1 changing as above. A comma
inside parentheses joins references into a list of areas. A space
between references selects their intersection. For example,
`SUM((A1,A2,A3) (A1,A5,A6))` sums just A1.

Choose a method followed by `-inline` for references written in the
formula or `-named` to define the lists as LeftSet and RightSet.
The left list contains A1 through AM individually. The right starts
as a copy. The range and direct controls use A1 through AM as a
single range even when the names are defined.

| Method | Expression before adjustment |
| --- | --- |
| list, range, args | SUM of the left list, the range or M separate arguments. Use inline for args |
| areas, idle | AREAS of the list or SUM of the list in an unused IF branch |
| first, last | INDEX of the first cell of the first or last area |
| pick, direct | Switch between those two cells on every edit using the INDEX area number or the row number in a single range |
| same, reverse | Sum the intersection of both lists in the same or opposite order |
| one, half, none | Keep just A1, odd positions or no positions in common by moving the other right references down by M |
| wide, edge | Intersect the list with the whole range or just A1 and sum |
| count, empty | AREAS of the intersection of identical or disjoint lists |

For empty intersections the expected result of SUM and AREAS is
`#NULL!`. ERROR.TYPE must return 1. Optional suffixes are as follows.

* Append `-kK` to list, areas, first or idle to cycle the first K
  addresses until the list has M entries. K must divide M. The sum
  is divided by the number of copies.
* Append `-tree` to inline list, areas, first, last, idle or pick to
  group neighboring pairs recursively while preserving their order.
  Also available after `-inline-k1`.
* Append `-pP` to inline list, range, args, first, last, pick, direct or
  areas to split M consecutive cells into P equal blocks. The direct
  control switches between A1 and the start of the last block.

Use 4–2,048 readers and M ≥ 2. Limit M to 240 for intersections and
args, otherwise 1,024 inline or 512 named, with N × M ≤ 65,536.
For `-pP` use 2–240 blocks with N × P ≤ 65,536, M ≤ 32,768 and
N × M ≤ 2,097,152 instead.

### Intersecting rows and columns

Use `pair-overlap-use`. M is now the number of bands in each of
four named lists on a 2M by 2M square starting at C1. Only diagonal
cells contain numbers, each equal to its row. ColsA and RowsA select
the first M columns and rows as separate areas. ColsB and RowsB
retain the first M, rounded-up half, one or zero bands for `all`,
`half`, `one` or `none`. Remaining bands move M positions forward.

* `cross` intersects each column list with its row list first.
  `group` intersects columns with columns and rows with rows first.
  `left` and `right` start at opposite ends of ColsA, RowsA, ColsB, RowsB.
* `size` counts areas with AREAS. `sum` adds the selected values.
  Retaining K bands on each axis gives K² areas and sum K(K + 1)/2
  for K > 0. For zero bands check the same error as above.

Use 4–2,048 readers, 2–64 bands and N × M⁴ ≤ 67,108,864.

## Looking up worksheets

[Results and commands](TABS.md) · [Workbook generator](tabs.ps1)

```powershell
./tools/scale-suite/run.ps1 -SheetRefs -Readers 128 -Tabs '8,32' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -SheetRefs -Readers '64,256' -Tabs 64 -Shapes 'map-indirect-switch-tail,map-indirect-back-tail,once-indirect-switch-tail' -Runs 3 -Excel
```

Use 4–8,192 results N in column B on Sheet1 and 2–192 data sheets M
with N × M ≤ 262,144. Each data sheet contains just A1. The initial
value on data sheet i is i. Change Sheet1!A1 from 1 to 2 to 1 to 2.
Column B adjusts for the expected lookup result so that each value
must equal its row number plus Sheet1!A1. Both engines check each
result after calculation and each write. DNA checks how many formulas
published and verifies the saved workbook. Excel checks for a blank
below the last result.

### Reference and name comparisons

Start with `method-target-style`, for example `indirect-last-tail`.

| Method | Result before adjustment |
| --- | --- |
| direct, indirect | The target's A1 by address or by INDIRECT of its name joined to !A1 |
| ref, text | The target's sheet number from SHEET with a reference or a text argument, minus one for Sheet1 |

Target `first`, `middle` (rounded up), `last`, or `cycle` through
the sheets in order. Use `switch` to change from first to last when
the edit changes from 1 to 2, or `back` for the opposite direction.
For direct and indirect, `live` reads the last sheet, where A1 now
depends on Sheet1!A1. Only this dependency transmits the edit.

* The styles `short`, `front` and `tail` give names like D_001,
  D_001_Company_Expense_Report and D_Company_Expense_Report_001.
* For last, `others`, `early` and `late` keep the final name in
  tail style. They put the other sheets' numbers immediately after D,
  Company and Expense respectively. `alone` uses front on the last
  sheet and tail everywhere else.
* For direct, indirect and map-indirect with last-tail, append
  `-atP` to swap the target into data position P. Use 1, 2, 4, 8,
  16, 32, 48, 64, 80, 96, 112 or 128 up to M. Both the formula
  and the target's contents stay fixed.

For short, front and tail, prefix the shape with `shared-` to put the
expression in C1 once and reference it in N formulas. Exclude cycle.
Alternatively, `map-` calls indirect or text inside MAP over SEQUENCE(N).
The cycle variant generates the three digits using RIGHT. The
`once-` prefix performs one lookup outside SEQUENCE and adds the result.
Both return one spill. Exclude middle from both and cycle from once.
Use length in place of text to check the name length without a lookup.
The four mixed styles also work with map-indirect and map-text for last.

### Sheet counts and totals

For the three basic styles, use `local-style` for Sheet1!A1 alone,
`total-style` for SHEETS() or `absent-style` to check for #N/A from
SHEET of the missing name numbered M + 1. Use `sum-target-style` or
`sheets-target-style` with a 3D reference. Choose `all`, `early` or
`late` for all data sheets, the first two or the last two.
Both methods also accept the shared prefix.

With sum, five additional targets use all M sheets. The total alone
transmits the edit. For `start` or `finish` just the first or last
sheet reads the edit. For `parallel` all sheets read it directly.
For `chain` or `reverse` each successive sheet adds one to the
previous value or subtracts one from the next. The three cases
where every sheet changes normalize the sum by M.

## Working days and holidays

[Results and commands](CALENDAR.md) · [Generator](calendar.ps1)

```powershell
./tools/scale-suite/run.ps1 -Calendar -Shapes 'work-weeks-vector,jump-weeks-vector,net-weeks-vector' -Readers 32 -Inputs '16,256,4096' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Calendar -Shapes 'work-live-map,work-numeric-map,work-coerce-map,work-cached-map' -Readers '16,64' -Inputs '32,512' -Runs 3 -Excel
```

Choose `method-pattern-form`. N is the number of results in B and M
is a count of weeks or holiday entries. A1 goes from 1 to 2, back to 1
and again to 2. The generator adjusts the calendar answers so every
result equals its row number plus A1. Both engines check all results
after each calculation and write. DNA checks the publication count
and saved workbook. Excel checks for a blank below the last result.

* Use `cells` for N formulas, `vector` for a single spill with a
  SEQUENCE argument and `map` for MAP over SEQUENCE. Use `once` to
  calculate one scalar result and add SEQUENCE. Here i is the output
  index starting at 1, or zero inside the scalar calculation.
* Use `work` or `net` for WORKDAY or NETWORKDAYS and `intl` or
  `netintl` for their INTL versions with weekend code 1.

### Counting weeks

Start on a Monday, using serial 42002 plus seven times (i + A1).
Pattern `weeks` advances M weeks. WORKDAY takes 5M working days.
NETWORKDAYS counts the 7M days ending on the preceding Sunday.
Methods `one` and `seven` use WORKDAY.INTL with only Monday working
or every day working, taking M or 7M working days. Method `jump`
adds M − 1 weeks directly and uses WORKDAY for the last week.

Except for jump, try `reverse` to count backwards from M weeks later
or `offset` to move A1 from the start date to the number of weeks.
Use `on` and `off` to switch from zero to M weeks or back. NETWORKDAYS
adds one week to both distances to avoid an empty interval.
For work, jump or net with weeks, append `-hK` to add K distinct
holidays beyond the interval. K can be 1, 4, 16, 64, 256, 1024 or 4096.

### Varying the holiday table

M counts entries in C. The first four patterns use the same Monday
start as weeks. WORKDAY asks for one working day and NETWORKDAYS
counts Monday and Tuesday. Method `zero` uses WORKDAY with zero days.

| Pattern | Holidays |
| --- | --- |
| future, past | M distinct serials after or before the interval |
| repeat, sparse | One future serial repeated M times or only the first and last positions populated |
| live, copies | C1 moves between Tuesday and Monday. The remaining dates are distinct future serials or copies of one |
| numeric | Same as live, storing the numbers as decimal text |
| coerce, cached | Add zero to the numeric text range where used, or bind that conversion once with LET |
| iso, isocopies | As live or copies with dates written as yyyy-mm-dd text |
| convert | Add zero to the ISO date text range where used |

From live onwards the edit changes only the holiday through C1.
WORKDAY asks for the day after Monday 2014-12-29 and NETWORKDAYS
counts Tuesday alone. The vector adds zero times SEQUENCE to the start
date. Only the holiday can change the result on edit. Use a spill form
for coerce, cached and convert. See the [observed refusals](CALENDAR.md#date-text)
before running ISO cases. Those deliberately exercise a failure path.

### Limits and error results

For work or intl, let K = M + i. Start K weeks before the maximum
serial 2958465. The `edge` pattern checks that 5K working days lands
on that date. For `invalid`, `below`, `limit` and `over` use 5K + 1,
7K − 1, 7K or 7K + 1 working days. Use `toggle` to alternate between
limit and over or `swap` for the opposite direction. For `low` and
`lower`, start at serial 7K and subtract 7K or 7K + 1 working days.
All these cases except edge require #NUM! via ERROR.TYPE.

Use 4–8,192 outputs. For weeks and error results use 1–131,072 weeks
with N × M ≤ 8,388,608, or N × (M + N) ≤ 8,388,608 for the date limits.
For the holiday table use 1–32,768 entries. Limit N times the number
of holiday entries to 1,048,576, including the optional `-hK` cases.
For `-hK` also keep N × M × K ≤ 536,870,912. The largest tested
combination took about five seconds per calculation in Excel.
Start small, especially for large offsets in Excel.

## Matching text with SEARCH and FIND

[Results and commands](TEXTSCAN.md) · [Generator](textscan.ps1)

```powershell
./tools/scale-suite/run.ps1 -TextScan -Shapes 'search-last-vector-k16-u122,search-last-vector-k16-u123,find-last-vector-k16-u123' -Readers 8 -Inputs '16,256,2048' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -TextScan -Shapes 'search-last-cells-k16-u123,search-last-once-k16-u123,search-static-vector-k16-u123' -Readers '4,16,64' -Inputs 512 -Runs 3 -Excel
```

Use `method-pattern-form-kK` with an optional `-uU` suffix. The
method is `search` for case-insensitive SEARCH with wildcards or
`find` for case-sensitive FIND. K is the pattern width. N
(`-Readers`) counts output rows and M (`-Inputs`) is the initial
number of characters before the match in the default case.

C1 contains the text to search. D1 contains K − 1 copies of `a`
followed by `b`. E1 contains the search pattern. A1 changes from
1 to 2, back to 1, then to 2. Ordinarily the generator prefixes
D1 with M + A1 − 1 copies of `a`. The first match starts at M + A1.
The formula subtracts M and adds the row number. Every variant
must return that row number plus A1 after every calculation.

* `cells` uses one formula per row. `vector` passes start positions
  as a SEQUENCE array. `map` calls the function inside MAP for each
  position. Unless specified below, the start is one plus zero
  times the row index. `once` searches once with index zero and
  adds SEQUENCE to that scalar.
* `-uU` changes `b` to a character with decimal code 121, 122, 123,
  124, 125, 163, 233 or 8211. Use `fill` with a suffix to change
  the repeated `a` instead. This also accepts code 97 for `a`.
* `last` uses D1 as written. `first` moves the marker to the front of
  D1 and E1, keeping the position of the first match fixed. `skip`
  starts at M + 1. `exact` starts at M + A1. `vary` cycles the start
  through 1 to M.
* `static` stores the word at positions 1 and M + 1 in constant
  text. Only the start argument changes, from 1 to 2 or back.
  Use M ≥ K. `flip` and `swap` change the prefix length between
  zero and M in opposite directions.
* `toggle` and `reverse` switch the final character of both the
  word and the pattern between `z` and a left brace. `spot` inserts
  one left brace in place of the middle `a` in the M-character
  prefix. `stripe` replaces every sixteenth `a` starting at position
  one. These four use no suffix.
* For SEARCH, `fold` uses an uppercase pattern. For K ≥ 2, `any`
  changes the first K − 1 characters to question marks and `cut`
  changes just the penultimate character. Each question mark
  matches one character.
* `gone` removes the match when A1 is 2. For SEARCH with K = 255,
  `grow` and `shrink` append or remove one `x` to cross the width
  limit. These three use IFERROR to check recovery. For SEARCH
  with fixed K above 255 the test requires #VALUE! via ERROR.TYPE.

Use 4–8,192 readers, 1–1,024 pattern characters and M ≥ 1 with
M + K ≤ 32,766. Keep N × M × K ≤ 33,554,432. For SEARCH with U
above 122 or with toggle, reverse, spot or stripe keep the product
≤ 1,048,576. The suite checks all B values and DNA formula counts.
Excel must leave the next B cell blank.

## Extracting delimited fields

```powershell
./tools/scale-suite/run.ps1 -TextScan -Readers '32,256,1024' -Inputs '1,8192' `
    -Shapes 'before-series-vector-d1,before-fields-vector-d1,after-series-vector-d1,after-fields-vector-d1' `
    -Runs 3 -Excel -Out target/delimiter
```

See [results and reproduction commands](DELIMITER.md).
Use `before-MODE-FORM-dK` for TEXTBEFORE from the left and
`after-MODE-FORM-dK` for TEXTAFTER from the right. Column B returns
N integers (`-Readers`), each equal to its row plus A1. The source
formula in C1 changes with A1 through 1 → 2 → 1 → 2. D1 holds M
characters (`-Inputs`) beyond the requested fields. The delimiter list
has K entries starting with a colon. For K > 1 append `-last` to put
the colon after the unused alternatives z1 through z(K−1).

| Mode | Test |
| --- | --- |
| edge | Read A1 as a single digit beside the first or last colon |
| plain, locate | Omit the instance argument or use LEFT with FIND (before only, except vector) |
| dense, fold | Fill the rest with colons or enable case-insensitive matching |
| cut, flip | Take the two relevant characters first, always or only when A1 is 1 |
| direct | Take the digit with LEFT or RIGHT |
| vary | Alternate between two adjacent colons and keep the outermost digit |
| series | Extract N distinct four-digit numbers by requesting successive delimiters |
| fields | Split the same source once into rows with TEXTSPLIT and take N rows |
| offset | Read the same numbers by position with MID |

Forms are `cells` (N formulas), `vector` (one array formula), `map`
(one MAP callback per result) and `once` (one extraction added to
SEQUENCE). Use vector for fields. Series, offset and vary exclude once.
Direct, locate and offset use K = 1.

Use 4 ≤ N ≤ 4,096, M ≥ 1 and 1 ≤ K ≤ 64. The text length L is M + 5N
for series, fields and offset, M + 3 for vary and M + 2 otherwise.
L must be at most 32,767 and N×L×K at most 16,777,216.

## What-If Analysis data tables

[Results and commands](TRIALS.md) · [Generator](trials.ps1)

```powershell
./tools/scale-suite/run.ps1 -Trials -Shapes 'stack,separate,plain,plain-separate' -Readers 64 -Inputs '1,8,64' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Trials -Shapes 'column,row,both,copy-column,copy-row,copy-both' -Readers 64 -Inputs '1,8,64' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Trials -Shapes 'column-sum32,column-one32,row-sum32,row-one32' -Readers 64 -Inputs '1,8,64' -Runs 3 -Excel
```

N (`-Readers`) counts result cells across all tables. Each cell in
B reads one result starting in column E, in row order from left to
right. A1 is an ordinary input to the model. It changes from 1 to 2,
back to 1 and then to 2 again. Each B result must equal its row plus
A1 at each step. The file stores zero in every data table result
before calculation. A cached zero can never pass.

### Splitting a table

M (`-Inputs`) counts vertically stacked tables of N/M trials each.
Each substitutes the values in column D into an input cell in C.

* `stack` uses C1 for every table. `separate` uses a different cell in column C for each table.
  The model adds A1 to the substituted input.
* `plain` and `plain-separate` use ordinary formulas at the same
  positions. Each result adds its row's trial value to its header.
  Every input in C holds zero outside the trial.
* `link` adds one formula in G1 between A1 and every header.
  `quiet` moves the addition of A1 into B so the edit reaches no
  table. `touch` keeps the addition in just the first header.
  `frontK` or `backK` keep it in the first or last K headers.
  The other rows add A1 in B. K can be a power of two from 1 to
  256 and cannot exceed M.

### Changing the shape of a table

M is the width of one grid of N/M rows. `column` substitutes a
different value into C1 for each row and reads M formulas across
the top. `row` substitutes a different value for each column and
reads one formula per row on the left. `both` substitutes into C1
and C2 and reads one corner formula, C1 × M + C2 + A1. Prefix any
of the three with `copy-` for ordinary arithmetic in the same grid.

Append `-sumH` or `-oneH` to a grid case for H equal to 1, 8, 32 or
128. H helper formulas in UB each read C1. UA1 either sums all H
results and divides by H or reads the first result only. The model
uses UA1 in place of C1. This keeps the number of output cells and
the size of the model fixed while changing how much of it is needed.

### Changing which formulas contribute

Here M counts extra formulas in G alongside one vertical table.
For `idle` they read an unrelated zero in C2. For `fan` they all
read C1. In `chain` each reads its predecessor starting from C1.
None of these three models uses G. For `head` and `tail` the model
uses the first or last result of the fan. For `total` it takes the
sum divided by M. For `walk` it uses the last result of the chain.

Use N from 4 to 4,096 and M from 1 to 2,048. M must divide N for
stacks and grids. For stacks keep N × M at most 262,144.
Limit grids to 512 columns and N × H to 65,536.
For the extra formulas in G keep N × M at most 131,072.

## Formula checks away from What-If tables

[Results and commands](ISOLATED.md) · [Generator](isolated.ps1)

```powershell
./tools/scale-suite/run.ps1 -Trials -Shapes 'isolated-audit-other-tables,isolated-audit-other-plain,isolated-vacant-other-tables' -Readers '4096,131072' -Inputs '1,512' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Trials -Shapes 'isolated-audit-empty-t1,isolated-audit-empty-t32,isolated-audit-empty-t512' -Readers 131072 -Inputs 512 -Runs 3 -Excel
```

For `isolated-OP-DATA-LAYOUT`, N (`-Readers`) counts cells inspected in
column H. M (`-Inputs`) counts **results**, independent of the number
of What-If tables. A1 changes from 1 to 2, back to 1 and then to 2.
The first formula in B spills a sequence plus A1 and a correction
that must evaluate to zero. The next M formulas each read one result
in E, add the spill height and add A1. Every B value must equal its
row number plus A1.

* DATA can be `empty` (blank H), `numbers` (row numbers), `spill` (row
  numbers plus A1 from one SEQUENCE) or `other` (blank H on a separate,
  empty sheet, for the four-output operations only).
* OP with four outputs reduces ISFORMULA (`audit`), the lengths of
  available FORMULATEXT strings (`length`), ISBLANK (`vacant`) or the
  values (`total`) to a sum and subtracts the expected answer. `off`
  omits the read. `pulse` runs the audit only at A1 = 1, `reverse` only
  at A1 = 2. `swap` switches from audit to vacant at A1 = 2.
* OP with N outputs checks each position using ISFORMULA (`kind`),
  FORMULATEXT length (`text`), ISBLANK (`blank`), direct values (`value`),
  BYROW with ISFORMULA (`by`) or MAP with INDEX (`map`). Controls broadcast
  a SUM or COUNT difference (`sum`, `count`) or zero (`bare`).
* LAYOUT uses M single-result What-If tables (`tables`), ordinary
  formulas in the same cells (`plain`), or only the first K tables
  with ordinary formulas for the rest (`kK`, e.g. `k32`). Use `tT`
  (e.g. `t8`) for T tables of M/T results each.

Use N from 4 to 262144 and M from 1 to 512. K and T range from 1 to M
and T must divide M. N is capped at 65536 for N outputs, numbers or
spill data, and at 16384 for BYROW and MAP.

## Structured references in Excel tables

[Results and commands](RECORDS.md) · [Generator](records.ps1)

```powershell
./tools/scale-suite/run.ps1 -Records -Shapes 'field-last-wide,text-last-wide,map-last-wide,once-last-wide' -Readers '16,128' -Inputs '8,512' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Records -Shapes 'field-last-wide-p1,field-last-wide-p128,field-last-solo-p128,address-last-wide-p128' -Readers 128 -Inputs '16,1024' -Runs 3 -Excel
```

Use `method-position-layout` and optionally append `-id` or `-pK`.
N (`-Readers`) is the number of B results. M (`-Inputs`) is the
number of field headings, starting in C1. A1 goes from 1 to 2, back
to 1 and then to 2. Every B result must equal its row plus A1.

### Layout and position

* `wide` puts all M fields in one Excel table named Ledger.
  Headers are Key0001, Key0002 and so on. Row 2 holds 1 through M.
  `early` and `late` pad the names with 96 copies of `x` after or
  before the digits, keeping their length constant.
* `solo` includes only the selected column in Ledger. All other
  headings and values stay in place, outside the table. `split`
  creates M adjacent one-column tables named Ledger_0001 and so on.
* `first`, `middle` and `last` read field 1, the midpoint rounded up
  or field M. The formula subtracts the field number and adds the row
  and A1. `live` changes the last value to a formula adding A1 to M.
  The result must then follow A1 solely through this cell.
* `flip` and `reverse` switch between the first and last fields on
  each edit. `cycle` advances each reader one field on edit and wraps
  around. Use these with text, map, local or whole and at least two
  fields for flip and reverse. They require a layout other than solo.

### Methods

| Method | Formula under test |
| --- | --- |
| field, span | SUM of the field or a range with that field at both ends |
| pick, whole | INDEX of the field or of the table's #Data section. For a changing position across split tables, whole uses the ordinary row range |
| address | SUM with a direct A1-style cell reference |
| text, local | SUM of INDIRECT using the structured name or an A1-style address |
| map | One spill evaluating the structured INDIRECT inside MAP over SEQUENCE |
| once, let | One spill adding SEQUENCE to a single lookup, optionally bound with LET |
| row, line, point | INDEX by row in one field, the #Data section or an ordinary column range |
| this | A structured #This Row reference alongside the table |

The last four methods extend the table through row N. The selected
field holds the field number plus the row number. Other columns are
empty below row 2. B1 checks A1 directly because it sits beside
the headings. Use first, middle or last for these methods.

For individual formulas, `-id` replaces ROW() with its integer value
except for this, which has no ROW(). `-pK` cycles through K formula
texts that add and subtract the same five-digit number. Choose K
between 1 and the number of data readers. Both options preserve the
answers. Spill methods take neither suffix.

Use 4–8,192 results and 1–4,096 headings. Limit split to 256 headings.
Keep N × M at most 1,048,576 or 262,144 for early and late.

## Concatenating text with ampersands

```powershell
./tools/scale-suite/run.ps1 -Extract -Readers '8,32' -Inputs '256,8192' -Shapes 'join-front-vector-k128,join-last-vector-k128,join-front-vector-k128-once,join-front-cells-k128' -Excel
```

Each result joins its numeric ID (row number plus A1) to K pieces
of text. Together the pieces contain M copies of the letter q. Column B
returns the ID only if Excel's `=` comparison agrees with the ID joined
to one independent string in D1. A mismatch gives zero. The harness
checks all N numeric answers as A1 changes from 1 to 2 to 1 to 2.

Use `join-<position>-<form>-kK[-groupG|-tree|-once][-empty|-tailT]`.
Choose `cells` for N ordinary formulas or `vector` for one spill over
E1 through EN.

* `front`, `last` and `atP` place the long piece from C1 first, last
  or at position P (1 < P < K). Each other piece reads one q from C2.
  Append `-empty` to use literal empty strings and put all M letters in C1.
* With `front` and K ≥ 3, `-tailT` puts M − T letters in C1, T letters
  in C2 and K − 2 literal empty strings between them. Use 1 ≤ T < M.
  Vary T to change only the length carried through those empty strings.
* `even` divides M evenly among K pieces and requires M divisible by K.
* By default the formula starts with the ID and appends one piece
  at a time. `groupG` puts each group of G pieces in parentheses.
  G must divide K and satisfy 1 < G < K. `once` groups all K pieces.
  `tree` pairs adjacent terms, including the ID, until one result remains.

N (`-Readers`) ranges from 4 to 8,192. K ranges from 2 to 512 with
`join-front-cells-k1` and `join-front-vector-k1` as single-piece controls.
M (`-Inputs`) must be at least K, or 1 with `-empty` and T + 1 with `-tailT`. Leave room for
the digits of N + 2 within 32,767 characters. Limit N × M to 4,194,304,
N × K to 131,072 and N × M × K to 134,217,728.
See [results and reproduction commands](JOIN.md).

## Extracting characters from shared text

[Results and commands](EXTRACT.md) · [Generator](extract.ps1)

```powershell
./tools/scale-suite/run.ps1 -Extract -Shapes 'head-vector-v2,tail-vector-v2,tail-vector-v1,tail-once-v2' -Readers '16,256' -Inputs '512,16384' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -Extract -Shapes 'walk-vector-v2,back-vector-v2,walk-cells-v2' -Readers '64,512' -Inputs '1024,8192' -Runs 3 -Excel
```

Use `operation-form-version` with an optional suffix. N (`-Readers`)
counts B results and M (`-Inputs`) counts UTF-16 units in C1. Use
4–16,384 results and 8–32,767 units. Keep N × M at most 33,554,432.
A1 goes from 1 to 2, back to 1 and again to 2. Each result must
equal its row plus A1. The default text starts with AB and ends
with BA so that CODE of the selected letter minus 64 returns A1.

| Operation | What changes |
| --- | --- |
| head, tail | MID reads one character at A1 from the start or end |
| left, right | Take A1 characters, then read the innermost letter |
| short | LEN of the last A1 − 1 characters, plus one |
| empty, past | MID takes zero characters near the end or one beyond it. Require length zero |
| len | Subtract the known length from LEN and add A1 |
| midb, rightb, lenb | ASCII controls using the B variants of tail, right and len |
| atK | MID at A1 plus the nearest even offset at or below K percent of M − 2. Use integer K from 0 through 100 |
| walk, back | MID moves forward or backward by one position per row, wrapping after M − 1 positions |

The last three position selectors use alternating AB. For walk and back,
the formula adjusts for the parity of the offset. `cells` uses individual
formulas with ROW(). `map` uses one MAP over SEQUENCE. `vector` passes
an array of positions or counts to the function by adding zero times
SEQUENCE to A1. `once` evaluates one scalar expression and adds SEQUENCE.
Use walk and back without once, and len and lenb without vector.

`v1` omits the workbook version extension. `v2` sets CompatibilityVersion
2. The Excel run checks the opened version. Optional suffixes change C1.

* `wide`, `single` and `pair` replace the ASCII padding with U+4E2D,
  one U+1F600 plus ASCII, or as many U+1F600 as fit plus any leftover
  ASCII. Each supplementary character takes two UTF-16 units. Adjust
  LEN and MID expectations for the workbook version.
* `live` makes C1 a formula that changes both end letters with A1.
  B reads only C1. Use with head, tail, left or right and omit vector.

Use the B variants, atK, walk and back without suffixes.

## Implicit intersection and recalculation

[Results and commands](IMPLICIT.md) · [Generator](implicit.ps1)

```powershell
./tools/scale-suite/run.ps1 -Implicit -Shapes 'at-outside-right-chain16,at-outside-right-table-chain16,at-outside-right-extra-chain16,point-outside-right-chain16' -Readers '16,128' -Inputs '2,64' -Runs 3 -Excel
```

Use `method-source-place`, then an optional range modifier, then an
optional helper suffix. N (`-Readers`) is the number of rows starting
at row 2. M (`-Inputs`) counts extra source rows below them. The
full reference covers N + M rows. Each reader should select just
its own row. A1 goes from 1 to 2, back to 1 and again to 2. Every B
value including the extra check in B1 must equal its row plus A1.

| Method | Read in row i |
| --- | --- |
| point | The same row of the source column |
| legacy, abs | An ordinary range in arithmetic or inside ABS |
| at, marked | Explicit @ on the range, stored as SINGLE. Only marked uses a one-cell dynamic array for the reader |
| index | INDEX at ROW() minus one |
| name | A workbook name for the range in arithmetic |
| column | The entire column in arithmetic |
| this, field | Ledger's Amount field with #This Row or with legacy intersection |
| anchor, hash | Explicit @ on a spill reference or INDEX into that spill |

Use `right` for C, `left` for A, or `other` for column C of a separate
sheet. Exclude left for column and other for spill. Use anchor and hash
only with spill. Source values start at 2. A changing source cell adds
A1 to its row number. Where the selected source is fixed, B adds A1.

| Source | Contents |
| --- | --- |
| outside, last | Only the first or last extra row changes. Other rows are literals |
| inside | Only the last selected row changes. Other rows are literals |
| live | Every source row changes |
| head, tail | Only the first N or the last M change. The rest calculate ROW() |
| pad | The first N are literals and the last M change |
| cold, values | All ROW() formulas or all literals |
| blank | N literals followed by M blanks |
| spill | One changing SEQUENCE fills all N + M rows |

### Range modifiers

* `trim` drops the M extra rows from the reference. `uK` cycles
  through K endpoints, shortening by zero through K minus one rows.
  K cannot exceed N or M + 1. Omit uK with name.
* `table` adds an Excel table exactly covering the source and its
  heading. `minus` or `extra` ends the table one row earlier or later.
  `under` or `over` instead ends the reference one row earlier or later.
  These five options require right and exclude blank and spill.
* Use this and field with table. The only modifier for point is table.
  Omit modifiers for column, anchor and hash.

### Following the selected value through other formulas

By default B reads the source directly. Append `-chainK` to put
the reader in D, then K minus one formulas to its right, each adding
one to the previous cell. B reads the last cell and subtracts K minus
one. Alternatively `-viaK` puts one reader in D and adds the sum of
SEQUENCE(K) minus its known total. Use via0 for no added work.

The suite checks the exact first and full publication counts. On
each edit it checks that all required results are published and
allows additional publications only up to the number of unchanged
helpers potentially reached through the input ranges. Actual counts
are in the DNA samples. This allows subsequent engines to avoid
unnecessary work without failing the test.

Use N from 4 to 4,096 and M from 1 to 16,384. Limit N to 1,024 for
marked and keep N × (N + M) at most 8,388,608. For chains use K from
1 to 128 and N × K at most 16,384. For via use K from 0 to 4,096 and
N × K at most 1,048,576.

## Scheduling many short formulas

```powershell
./tools/scale-suite/run.ps1 -LevelGrid -Shapes 'route-plain-line-cold,route-plain-line-cold-delay64' -Readers 64 -Inputs '63,64,65' -Threads 4 -Runs 3 -Excel -Out target/route-width
```

Here N (`-Readers`) counts groups of formulas and M (`-Inputs`) is the
width of each group. Column B from B2 has N × M ordinary formulas.
Every B result including B1 must equal its row number plus A1 as A1
changes from 1 to 2, back to 1 and again to 2. Compare the same sizes
with one, two and four workers in separate output folders.

Use `route-<kind>-<layout>-<mode>[-up][-far][-delayD]`. A single extra
formula outside the graph can be ordinary (`plain`), a one-cell dynamic
array (`array`) or a one-cell legacy array (`cse`). It calculates `1+1`
in `cold` mode or `$A$1+1` in `live` mode. B1 checks this value. The
marker goes in D1 unless moved by `blockK` or `-far` (column ZZ).

| Layout | What a formula reads |
| --- | --- |
| flat | A1 throughout |
| line | Same position in the previous group, forming M independent chains |
| fan | First cell of the previous group |
| meshK | K consecutive cells of the previous group, wrapping at the end. K can be 2, 4, 8, 16 or 32 |
| blockK | Same chains as line, stored one complete chain at a time. Place the marker beside the end of chain K, where 1 ≤ K < M |

The first group reads A1. Use `-up` with line, fan or mesh to reverse
group order. With line and M ≥ 2, `-delayD` changes just the start
of the last chain to depend on link D of the first chain, 1 ≤ D ≤ N.
This is a dependency change. The test never sleeps.

Use N from 2 to 16,384 and M from 1 to 4,096. Limit N × M to 16,384.
For meshK, M must be at least K and N × M × K at most 131,072.
See [results and commands](ROUTE.md).

## Dependency levels around array formulas

Vary the number of rows N (`-Readers`) and length of a chain M (`-Inputs`)
independently. Compare a long dependency path with a one-formula change
that keeps all values and formula counts intact. See [results](LEVELS.md).

```powershell
./tools/scale-suite/run.ps1 -LevelGrid -Shapes 'mix-array,mix-array-cut1,mix-plain,deep-array' -Readers '64,256' -Inputs '256,2048' -Threads 4 -Runs 3 -Excel -Out target/levels
./tools/scale-suite/run.ps1 -LevelGrid -Shapes 'mix-array,mix-array-cut1,mix-plain,deep-array' -Readers '64,256' -Inputs '256,2048' -Threads 1 -Runs 3 -Out target/levels-serial
```

Use `layout-kind[-strideK|-packK|-frontK][-cutL][-workW]`. Replace the
capital letters with positive integers. B1 starts at 1 + A1, then each B
through row M adds one to the previous value. With `cutL` just the first
of the last L formulas restarts at ROW() + A1. Both chains still change.

In the next N rows, C, D and E each return the row number plus A1, either
directly or via the last seed in B (subtracting M).

| Layout | Columns using the last seed |
| --- | --- |
| `mix` | C |
| `swap` | D |
| `flat` | None |
| `deep` | C, D and E |
| `climb` | First C, then each subsequent C adds one to the previous C |

* `plain` uses ordinary formulas. `array` stores exactly the same E
  expression as a one-cell dynamic array. `cse` uses an array formula
  without dynamic array metadata. `one` and `spill` use SEQUENCE with
  the same starting value and one or two columns respectively.
* By default all E cells in those rows use the specified kind. For any
  kind except `plain`, `strideK` selects every Kth row starting at the
  first. `packK` and `frontK` select the same count together at the end
  or start. Unselected cells use ordinary formulas.
* `workW` adds SUM(SEQUENCE(W)) to each C and subtracts W(W+1)/2.

Each new B returns C if C, D and E agree and any spill child F equals
C + 1. Otherwise it returns zero. The suite checks all M + N values in B
against row number plus A1, including the edit cycle 1 → 2 → 1 → 2.
There are M + 4N formula anchors.

Use 4–4,096 rows, 1–16,384 seeds, K ≤ N, L < M, W ≤ 4,096 and
N × W ≤ 1,048,576. N × M (N × (M + N) for `climb`) must be at most
33,554,432.

## LET bindings around a LAMBDA

Change how many local names exist when Excel or DNA creates a callback
while keeping its calculation and all the surrounding LET assignments
intact. See [measurements](CAPTURES.md).

```powershell
./tools/scale-suite/run.ps1 -Captures -Shapes 'fold-first,fold-last,map-first,map-last' -Readers '128,1024,8192' -Inputs '1,32,124,248' -Runs 3 -Excel -Out target/captures
```

Use `method-placement[-text|-blockK]`. N (`-Readers`) controls the number
of elements and M (`-Inputs`) the number of LET assignments after
`seed = A1`, excluding the callback. Each assignment adds one to the
previous value. The formula uses the final value once outside the
callback and subtracts the expected value, seed + M. With M above 124
the remaining assignments are in a second, nested LET.

* `first` defines the callback just after seed. `last` defines it after
  all M assignments. `afterJ` places it after assignment J. `inline`
  writes the LAMBDA directly where the helper expects it.
* `text` builds a string of length seed + M by appending one character
  per assignment and checks its length. `blockK` starts with a K-row
  SEQUENCE, increments all elements at each step and checks the first.
* All callbacks except `identity` read seed. None uses the M additional
  names. The formula compensates for seed and adds A1 to the final
  sequence, giving the row number plus A1 in every output cell.

| Method | Calculation | Outputs |
| --- | --- | ---: |
| `map`, `identity` | MAP over SEQUENCE(N), adding seed or returning the input unchanged | N |
| `vector` | Pass SEQUENCE(N) to the same adding callback once | N |
| `rows`, `cols` | BYROW on a column or BYCOL on a row, transposing the latter | N |
| `make` | MAKEARRAY returning row number plus seed | N |
| `scan` | SCAN adding seed to the accumulator at each step | N |
| `reduce`, `fold` | REDUCE adding seed N times, then check the total alongside a sequence | N or 4 |
| `sum` | SUM of MAP adding seed, then check the total alongside a sequence | 4 |

The four-output cases isolate repeated calls from the cost of publishing
a large spill. All cases check the A1 edit cycle 1 → 2 → 1 → 2. Use
4 ≤ N ≤ 32,768 (16,384 for `cols`), 1 ≤ M ≤ 248, 1 ≤ J < M,
1 ≤ K ≤ 4,096 and M × K ≤ 131,072.

## Reading blanks near array formulas

The `-ArrayReach` family varies N readers (`-Readers`) and M independent
one-cell formulas (`-Inputs`). See [results and commands](REACH.md).

```powershell
./tools/scale-suite/run.ps1 -ArrayReach -Shapes 'read-array-right,read-array-left,literal-array-right,read-array-right-once' -Readers '8,32,128' -Inputs '4,32,128' -Runs 3 -Excel -Out target/reach
./tools/scale-suite/run.ps1 -ArrayReach -Shapes 'is-cse-right-r64-here63,is-cse-right-r64-here64,is-cse-right-r64-away64' -Readers 1024 -Inputs '128,2048' -Runs 3 -Excel -Out target/reach-height
```

Use `operation-kind-position[-rR][-(here|away|spill)H][-audit|-wall|-fill|-once|-spreadKatL|-packKatL]`.
The probe is the cell the readers test. It is empty unless the operation
specifies a zero. Every reader in B must equal its row number plus A1
through the edit cycle 1 → 2 → 1 → 2.

| Operation | What the reader tests |
| --- | --- |
| `read`, `literal`, `calc` | Direct addition of an empty cell, a stored zero or a formula returning zero |
| `blank`, `total`, `count` | ISBLANK, SUM or COUNTBLANK on the empty cell |
| `indirect`, `offset`, `row` | INDIRECT of its address, OFFSET by zero or ROW |
| `is`, `value`, `has` | ISFORMULA on the empty cell, stored zero or zero formula |
| `text`, `shown` | FORMULATEXT on the empty cell with IFNA, or length of the formula `=0` |

The M independent formulas return 1. They begin in E1 and occupy alternate
columns, leaving room for a probe in each gap.

* `plain`, `cse` and `array` store the same expression as ordinary,
  legacy array and dynamic array formulas. `one` uses SEQUENCE(1).
* `lower` puts the dynamic array formulas in row 2. `stack` puts them
  in a single column. `tileK` uses K occupied columns and M/K rows.
* `left` selects column D. `right` selects column 4 + 2M even when
  the formulas are stacked. `pJ` selects the gap after occupied column
  J. `xL` selects absolute column number L past all the formulas.
  `rR` selects the row (default 1).
* An additional array in C5 returns 1 through H. `hereH` uses a legacy
  array (default H = 1). `awayH` moves it to another sheet. `spillH`
  uses a dynamic SEQUENCE on the original sheet.
* B1 also reads a check in C2 that verifies the two endpoints and the
  additional array total. `audit` checks the sum of the entire block of
  M formulas instead of its endpoints. `wall` stores a zero just past
  the last occupied column in the first row of that block. `fill` puts
  a zero after every formula. `once` computes A1 plus the probe test
  once in C3 for all B readers.
* With a probe at XFD1, `spreadKatL` puts K zeros in row L starting in
  column 273, one every 16 columns. `packKatL` puts the same K zeros
  side by side from column 273. Use 1–999 zeros, row 2–999, M ≤ 128
  and zeros × N × M ≤ 2,097,152.

Use N from 4 to 8,192, M from 1 to 4,096 and N × M up to 16,777,216.
For `tileK`, K must divide M and be at most 999. J must be within the occupied
column count. R and H are 1 to 4,096. The probe column is at most
16,384 and must be beyond any added zeros. For dynamic one-cell
formulas M is at most 512 (256 with `audit`), N × M at most 65,536
and N × M × (probe column + probe row) at most 33,554,432.

## Forecasts over shared history

`-Fit` varies N predictions (`-Readers`, 4–16,384) independently of M
historical pairs (`-Inputs`, 2–65,536). Keep N × M at most 1,048,576.
The [measurements and commands](FIT.md) compare identical outputs
from one spill, a MAP and separate cells.

```powershell
./tools/scale-suite/run.ps1 -Fit -Readers '8,32,128' -Inputs '64,256,1024' -Runs 3 -Threads 1 -Excel
```

Use `method-mode` with an optional history suffix. The default history
is M distinct, evenly spaced x values centered on zero and y = 2x + 4.
Each B result must equal its row number plus A1 after normalization.

* `linear` uses FORECAST.LINEAR, `forecast` uses FORECAST and `split`
  evaluates SLOPE and INTERCEPT explicitly.
* `vector` predicts at SEQUENCE(N) + A1. `cells` predicts at ROW() + A1
  in each B cell. `map` computes each prediction in a LAMBDA.
  `split-cached` binds both coefficients in LET outside MAP.
* `repeat` supplies N copies of A1, while `once` supplies a scalar A1.
  Both add SEQUENCE(N) after the prediction.
* `array` adds zero to known y. `shift` adds twice A1 to known y and
  predicts at SEQUENCE(N). These exercise computed histories.
* Append `-two` for alternating −1 and +1 (M even), or `-sparse` for
  just the two endpoints. Use sparse only with unmodified ranges.
  `split-cached` takes no suffix.
* For `linear` and `forecast` in `vector` or `once` mode, append `-first` or
  `-last` to place #DIV/0! at either end of known y. Use `-xfirst` or `-xlast`
  for known x. Use `-pK` or `-xpK` to choose row K in y or x (1 to M).
  `-flat` sets every x to 1, giving zero variance.
  `-short` omits the last x from the formula range. These cases
  subtract the expected ERROR.TYPE code (7 for unequal lengths, 2 for
  the others) before adding the expected sequence. A different error
  or a successful prediction fails the check.

## Choosing among alternatives

Use `-Choices` for a spill of N results (`-Readers`) and M alternatives
(`-Inputs`). [Findings, timings and commands](CHOICES.md) include a
one-cell selector that changes the cost of an unused branch.

```powershell
./tools/scale-suite/run.ps1 -Choices -Readers 16 -Inputs 2 -Runs 3 -Threads 1 -Excel `
    -Shapes 'choose-row-sum65536,choose-point-sum65536,if-row-sum65536,if-point-sum65536'
```

Use `method-selector` or `method-selector-suffix`. Every output in
column B must be its row number plus A1 through the full edit cycle.

* `choose` selects from 1 through M using CHOOSE. `switch` matches
  the selector to each number in order. `index` uses INDEX over
  SEQUENCE(M). `map` runs CHOOSE in a LAMBDA for each row and `cells`
  uses one CHOOSE formula per row.
* `first` and `last` select position 1 and M. `edge` selects the first
  when A1 is 1 and the last when A1 is 2. `cycle` traverses the
  alternatives repeatedly, shifting by one with A1. `scalar` uses one
  index for the whole spill, switching like `edge`. For `map` and
  `cells` the selector is always evaluated per row.
* With `choose`, append `-inline` to put SEQUENCE(N) in every branch,
  or `-shared` to reuse one SEQUENCE(N) through LET. These branches
  have identical outputs, so use the numbered cases to check routing.
* `-sumK` replaces the final number with a sum of K sequence terms
  adjusted to return M. Use `choose`, `switch`, `if`, `iferror` or
  `ifna`. The last three require M = 2 and this suffix. They test
  equality to 1 and either select directly or use #N/A to request
  the fallback. Use `first`, `last`, `edge`, `scalar` or `skip` (a
  constant 1). The following additional selectors always request
  the first alternative and sum the selected values before checking.

| Selector with `-sumK` | Expression |
| --- | --- |
| `value`, `cell`, `total` | `1`, `0*A1+1`, `SUM(SEQUENCE(1))` |
| `literal`, `pH` | `{1}`, `SEQUENCE(H,1,1,0)` |
| `row`, `zero`, `missing` | `INDEX(SEQUENCE(2),1)` with absent, zero or empty column argument |
| `point`, `matrix` | `INDEX(SEQUENCE(2),1,1)`, `INDEX(SEQUENCE(2,2),1,1)` |
| `horizontal`, `one`, `col` | `INDEX(SEQUENCE(1,2),1)`, `INDEX(SEQUENCE(1),1)`, `INDEX(SEQUENCE(1,2),0,1)` |
| `ref`, `computed` | `0*INDEX(A1:A2,1)+1`, `INDEX(0*A1:A2+1,1)` |
| `wrapped` | `SUM(INDEX(SEQUENCE(2),1))` |

Use N from 4 to 65,536 and M from 2 to 254 (127 for SWITCH), with
N × M at most 4,194,304. For `inline` and `shared` cap the product at
1,048,576. For `map` and `cells` use N ≤ 4,096 and N × M ≤ 65,536.
Use K from 1 to 262,144 and H from 1 to 65,536.

## Reading formula metadata

```powershell
./tools/scale-suite/run.ps1 -LineScan -Readers 8192 -Inputs 8192 -Shapes 'fact-by-empty,fact-by-empty-b128,fact-raw-empty,fact-byblank-empty' -Runs 3 -Excel
```

Use `fact-method-data`. N (`-Readers`) counts B results and M (`-Inputs`)
counts positions in column C. The data can be `empty`, `numbers` (row
numbers), `live` (formulas such as `=7+$A$1` in C7) or `mixed` (formulas
on even rows and numbers on odd rows). Each probe subtracts the expected
answer. B must equal row number plus A1 through 1 → 2 → 1 → 2.

| Method | Probe |
| --- | --- |
| kind, text | ISFORMULA or the length of FORMULATEXT, with IFNA returning zero |
| pair, twice, double | Both probes, two kind probes or two text probes. Weight the first difference by 128 |
| pulse, reverse | Use kind when A1 is 1 or 2 respectively, otherwise ISBLANK |
| turn | Use pair when A1 is 1 and twice when A1 is 2 |
| value, row, blank | Numeric value, row number or ISBLANK |
| type, address | CELL type or absolute address |
| raw | One ISFORMULA over the input range |
| by, bytext, bytwo, byboth | BYROW with kind, text, twice or pair |
| byblank, bycell | BYROW with ISBLANK or SUM |

With `spill`, C1 contains SEQUENCE starting at 1 + A1. The `shrink`
variant shortens it to floor(M/2) at A1 = 2 and restores it at 1.
Only C1 should count as a formula. Other probes check values and
blanks after a change. For these layouts use kind, blank, value,
raw, by, byblank or bycell, with no scalar row suffix.

The raw and BYROW cases require N = M. Other cases use MAP with
INDEX cycling through C1:CM. Append `-rows` to those MAP cases to use
one scalar formula per row instead. Alternatively, append `-bK` to
any base shape to split B into spills of up to K rows. Use K = 32,
128, 512, 2048 or 4096, K ≤ N, and at most 256 spills.

Use N from 4 to 32,768 and M from 2 to 32,768. For `-rows` limit N
to 8,192. With live or mixed data, cap M at 8,192 and the number of
B formulas times M at 1,048,576. The spill and shrink layouts
also cap M at 8,192. For pair, twice, double, turn, bytwo and byboth,
cap N at 16,384. See [results and commands](FACTS.md).

## Database functions and the last used row

[Results and commands](LIST-SCAN.md) · [Generator](list-scan.ps1)

```powershell
./tools/scale-suite/run.ps1 -LineScan -Shapes 'list-rows-step256,list-field-step256,list-rows-down,list-rows-step256-away' -Readers '64,1024' -Inputs '32,2048' -Runs 3 -Excel
./tools/scale-suite/run.ps1 -LineScan -Shapes 'list-rows-pack16,list-rows-tile16,list-map-tile16,list-once-tile16' -Readers 512 -Inputs '256,2048' -Runs 3 -Excel
```

For `list-OP-LAYOUT[-away]`, N (`-Readers`) counts answers on Sheet1
and M (`-Inputs`) counts unrelated numeric cells on Ledger. Use
`-away` to move them to Spare at the same addresses. Both sheets
always contain 1 in IG1048576, so their last used row and column
stay fixed. The database on Ledger has a heading in C1, one number
in C2 and two blank records. E1 repeats the heading and E2 is empty.
B1 through BN on Sheet1 must equal the row number plus A1 as A1
changes from 1 to 2, back to 1 and again to 2.

* `rows` uses DCOUNT without a field. `all` uses DCOUNTA without a
  field. Both count three records. `field` names field 1 in DCOUNT
  and `sum` uses DSUM on that field. Both return one.
* `short` ends the database at C2. `one` ends it at C3. `filled`
  fills C3 and C4 with ones. `match` uses E2 = 1 to reject blank
  rows. `rule` uses DSUM with the computed criterion `=C2>0` in F2
  below a blank heading.
* `switch` uses the omitted field at A1 = 1 and field 1 at A1 = 2.
  `reverse` exchanges the branches. `once` adds a single DCOUNT
  difference to SEQUENCE. `map` calls DCOUNT inside MAP.
* `down` fills H65 onward. `stepS` uses H at rows 64 + S, 64 + 2S,
  and so on. S ranges from 1 to 999. `pack4` and `pack16` put 4 or
  16 values per row beginning in column A, every 256 rows from row
  320. `tile4` and `tile16` keep those rows and put 16 columns
  between consecutive starting positions (A, Q, AG and so on).

N must be 4 through 8192, M from 1 through 8192, and N × M at most
8388608. The last stepped row must be at most 1048575.

## Spill placement and line scans

`-LineScan` checks B1 through BN after A1 changes from 1 to 2, back to 1
and again to 2. Each cell must equal its row number plus A1. Use
`-Readers` for N and `-Inputs` for M. See the [measurements and
reproduction commands](LINES.md).

```powershell
./tools/scale-suite/run.ps1 -LineScan -Readers 4 -Inputs '32767,32768,32769' -Runs 3 -Threads 1 -Excel `
    -Shapes 'probe-dyn-above-r32768,probe-one-above-r32768,probe-plain-above-r32768'
```

### One changing cell near a constant spill

Use `probe-kind-site`. A driver in D2 returns A1. Each of the N ordinary
formulas in B adds its own row number to the driver. A separate
SEQUENCE(M) reads no cells. Append `-verify` to add a check of its
last value to B1. Otherwise no formula reads the constant spill.

| Kind | Driver |
| --- | --- |
| `dyn` | Dynamic array SEQUENCE(1,1,A1) |
| `one` | Dynamic array A1+0 |
| `plain` | Ordinary formula A1+0 |
| `cse` | Fixed one-cell array formula A1+0 |

| Site | Constant spill anchor |
| --- | --- |
| `left`, `above`, `across`, `below`, `diag`, `lower` | C2, E1, E2, D3, E3, C3 respectively |
| `wall` | F2 with a literal zero at E2 |
| `far`, `bottom`, `remote` | XFD2, D50000, XFD50000 |
| `away` | E2 on a separate Data sheet |
| `above-rR` | E1 with the driver moved to D in row R |
| `lower-xX` | C3 spilling horizontally with the driver in column X of row 2 |

For `above`, `across`, `diag`, `wall` or `away`, insert `-kK` before
any `-verify` to generate K side-by-side spills and check the last
one when requested. Use K from 1 to 256, R from 1 to 65,536, X from
3 to 16,384 and M × K ≤ 262,144. Horizontal M is at most 16,382.

### A chain of spills with no formula references between them

Use `chain-kind-kH` with kind `dyn`, `one` or `plain`. The driver is
H columns right of C in row 2. Each successive row contains a constant
two-cell horizontal SEQUENCE starting one column farther left, ending
with an anchor in C. A vertical SEQUENCE(M) starts below that anchor.
Append `-sJ` to shorten step J to one cell (1 ≤ J ≤ H ≤ 128).
Append `-verify` last to check the bottom of the vertical spill in B1.

For both probe and chain cases use N from 4 to 4,096 and M from 1 to
262,144 subject to the limits above. Publication counts include N
ordinary formulas and the driver. Compare any additional publications
with the number of constant arrays. The runner accepts a change in how
many static arrays get published so future improvements can be measured.

### Reducing rows and columns

Use `row-source-operation` or `col-source-operation` to process N lines of
M cells with BYROW or BYCOL. Column results are transposed into B.
The formula subtracts the expected line result before adding the row
number and A1.

* `hash` and `range` use a constant rectangular SEQUENCE anchored at C1
  via C1# or an explicit rectangle. `live` and `bounded` change the start
  to A1. Append `-away` last to put the source on Data.
* `inline` builds the array within B1. `head` and `tail` store only
  the line number at its first or last cell. `blank` leaves it empty.
* Use `sum`, `max`, `count`, `first`, `last`, `size` or `skip` for SUM,
  MAX, COUNT, the first or last item, line length or a constant 1.
  Insert `-array` before any `-away` to add zero to the input.
* For a separate SEQUENCE, replace the operation with `anchor`, `corner`
  or `check` to read the anchor directly, the last cell directly or
  the last cell via INDEX. `detached` removes the read altogether for
  a constant SEQUENCE. Use `-cells` instead of `-array` with these
  operations to write individual formulas in B.

Use N from 4 to 8,192 and M from 1 to 8,192. N × M is at most 262,144
except for `head`, `tail` and `blank` without `-array` (16,777,216).

## Occupied ranges beside a dynamic array

[Measurements and commands](OCCUPANCY.md) · [Generator](occupancy.ps1)

```powershell
./tools/scale-suite/run.ps1 -Occupancy -Readers '8,64' -Inputs '64,4096' -Runs 3 -Excel -Out target/occupied
```

Changing A1 changes K one-cell formulas. N formulas in C read a separate
rectangle of M slots starting at E257. B1 through BN combine both results
so every checked value must equal its row number plus A1. B1 checks the sum
of all K drivers with an adjustment for the extra K−1 copies of A1.
Other B cells use the first driver. The rectangle never changes.

Use `-Shapes` with comma-separated names of the form
`driver-operation-fill[-kK][-wW][-rR]`. Example `dyn-sum-full-k4-w256-r1`
places four SEQUENCEs starting at D258 next to 256 columns of ones.

* `dyn` puts a one-cell SEQUENCE in D1. `past` puts it in the first
  column to the right of the rectangle. `one`, `cse` and `plain` store
  `=$A$1+0` as a dynamic array, legacy array or ordinary formula in D1.
* `sum`, `max` and `count` aggregate the rectangle. `size` multiplies
  ROWS by COLUMNS. `index` reads the first cell. `split` sums two
  disjoint row bands and needs at least two rows. `once` sums in C1
  and links the rest to C1. `unused` puts SUM in an untaken IF branch.
  `literal` uses only the expected number in a formula.
* `full` stores ones. `gap` omits the middle cell (zero-based index
  floor(M/2) in row order). `zero` stores zero there instead.
  `first` and `last` omit one end cell. `empty` omits every value.
* `-kK` stacks drivers in consecutive rows. `-wW` specifies the number
  of columns in the rectangle. Both default to 1. `-rR` moves the first
  driver to row 257 + R. R ranges from 0 through the rectangle height.

Use 4–4,096 readers and 2–131,072 slots. K is 1–256, W is 1–1,024
and must divide M. N × M × K cannot exceed 33,554,432.

## Dynamic reads beside fixed references

[Measurements and commands](FOOTPRINT.md) · [Generator](footprint.ps1)

```powershell
./tools/scale-suite/run.ps1 -Footprint -Readers '64,4096' -Inputs '1,1024' -Runs 3 -Excel -Out target/footprint
```

One formula in B1 spills N rows. It combines a calculation over D and E
with a separate term mentioning M cells in C. C contains ones. D holds
the row number and E holds that number plus one. Every B result must be
its row number plus A1 through the changes 1 → 2 → 1 → 2.

Use comma-separated shapes of the form
`method-list[-extra][-swap][-kK]`. For example,
`offset-cells-before-swap-k64` cycles through 64 rows using OFFSET,
switches columns when A1 changes and mentions D and E before the list.

* `offset`, `indirect` and `index` use MAP on SEQUENCE(N) to read
  one value per call. `fold` and `reduce` use REDUCE with OFFSET
  and INDIRECT respectively. They add the total to SEQUENCE(N) and
  subtract N × (N+1)/2. `identity` maps the row number to itself.
  `direct` uses the entire D range at once.
* `cells` puts C1 through CM as individual SUM arguments inside an
  untaken IF branch, in groups of up to 128. `repeat` repeats C1
  M times, `values` uses M ones and `band` uses one range. `sum`
  and `total` evaluate the list and the range respectively and
  subtract M.
* `before` and `after` mention the full D and E rectangle in an
  untaken SUM before or after the expression. `read` and `late`
  actually sum it and subtract the known total. `beside` and
  `wrong` use the empty F and G rectangle first, in the untaken
  branch and the evaluated SUM respectively.
* With `cells`, `atP` inserts D1 through EN as a single range argument
  in the inactive list after P cell arguments, from 0 through M.
  `headH` uses the same expression as `before` but stops the range at
  row H, from 1 through N.
* `-swap` reads D at A1 = 1 and E at A1 = 2, removing the extra one
  before the final addition of A1. `-kK` cycles through the first
  K rows, adjusting the result back to the running row number.
  Neither option applies to `direct` or `identity`.

N (`-Readers`) is 4–32,768. M (`-Inputs`) is 1–1,280. K is 1–N.
N × M cannot exceed 33,554,432.

## Discovering a link in a chain

[Measurements and commands](LINKS.md) · [Generator](links.ps1)

```powershell
./tools/scale-suite/run.ps1 -Branches -Depth '512,1024,2048' -Chains 1 -Shapes 'link-wake-up-one1,link-skip-up-one1,link-wake-down-one1' -Threads 1 -Runs 3 -Excel -Out target/link-edit
```

Each chain has D formulas including one source `=ROW()+$A$1`. Its other
formulas read the previous result and add the signed distance in rows.
Every result in B must equal its row number plus A1 through 1 → 2 → 1 → 2.

Use comma-separated shapes of the form
`link-method-direction[-stride][-selection][-padP]`.

* `up` starts at the bottom of each chain. `down` starts at the top.
  `flip` starts at the top when A1 is 1 and at the bottom when A1 is
  2. `back` reverses that choice. `-stride` interleaves the chains.
* The selection chooses which links use the method. Count from 1 just
  after the source, in the selected direction. Use `oneK` for position
  K, `firstK` or `lastK` for a group at one end or `everyK` for
  multiples of K. Other links use direct references. Omit the selection
  to apply the method to every link.
* `padP` adds P independent `=ROW()+$A$1` formulas after the chains.
  They neither read the chains nor feed them.

For a link to B8 the following methods obtain the number 8 + A1 before
adding the signed distance.

| Method | How it gets the number |
| --- | --- |
| direct, indirect, address | B8, INDIRECT of the text B8, or INDIRECT of ADDRESS(8,2) |
| offset, anchor | OFFSET from A1 to B8 or OFFSET from B8 with zero displacement |
| hint, decoy | INDIRECT, with B8 or C8 respectively in an IF branch taken only at A1 = 3 |
| unused, same | Direct B8, with INDIRECT or B8 in that unused branch |
| wake, sleep | Calculate 8 + A1 directly at A1 = 1 or 2 respectively. Otherwise use INDIRECT |
| skip | Like wake with direct B8 in place of INDIRECT |
| marked, beside | Like wake with B8 or C8 in an outer branch taken only at A1 = 3 |
| route, switch | Change the target from A1 to B8 using INDIRECT or OFFSET. Add 8 when reading A1 |

Use D (`-Depth`) from 2 to 8,192 and `-Chains` from 1 to 4,096.
The chains must contain 4–16,384 formulas in total and stay at or below
16,384 after padding. K is 1 to D−1. P is 1 to 9,999.

## Repeated array queries

```powershell
./tools/scale-suite/run.ps1 -Carry -Readers '256,2048' -Inputs '2048,16384' `
    -Shapes 'fold-size,fold-cached,fold-first,fold-once' -Runs 3 -Excel -Out target/carry
```

Cross N uses (`-Readers`) with M values (`-Inputs`). Each workbook has
one formula in B1. The expected spill is row number plus A1, including
after the restore and repeat edit. See [measurements and commands](CARRY.md) and
[INDEX with array indices](PICK.md).

* `fold` sums N zero differences with REDUCE, `map` adds one difference
  to each of N numbers and `many` writes N terms directly inside SUM.
  LET binds the vector once. Both `fold` and `many` return four rows.
* `carry` passes the M values through REDUCE. Compare `carry-pass` with
  `carry-guard` (always true IF), `carry-copy` (add zero) or `carry-trim`
  (append one value then remove it).
* For fold, map or carry, use `-size` for ROWS, `-first`, `-last` or
  `-pick` for INDEX at a fixed or cycling position, `-take`, `-drop` or
  `-select` for a one-value slice and `-count` for COUNT. Append `-flip`
  to skip the query when A1 is 1. Fold and map also support `-plain`
  (add zero), `-cached` (bind the dimension difference once) and
  `-once` (bind the first value difference once).
* `many` supports size, first, cached and once. For those four operations
  on many, fold or map, append `-fn2` or `-num2` to place a LAMBDA or
  number at interior position 2 (replace 2 with any index from 2 to M−1).
  Alternatively use `-ref` or `-array` for the same sparse column D with
  or without conversion to an array by adding zero (`-array` converts).
* `grow-append` and `grow-front` join N blocks of M values in N−1 steps.
  `grow-flat` uses one SEQUENCE for all N×M outputs. Except for sheet
  sources, a final `-row` uses a horizontal vector, with TRANSPOSE for
  carry and grow so the published spill stays vertical.

Use N from 4 to 32,768 (128 for many), M from 4 to 65,536 (1 to
65,536 for grow), N×M at most 67,108,864. Carry copy and
trim cap N×M at 1,048,576. Grow caps N×M at 65,536 and N×M×(N+1) at
16,777,216. Horizontal vectors are limited to 16,384 columns.

## Selecting rows and columns with array indices

```powershell
./tools/scale-suite/run.ps1 -Carry -Readers '16,256' -Inputs '8,256' `
    -Shapes 'pick-index-w128-tile8,pick-trim-w128-tile8,pick-cols-w128-tile8' `
    -Runs 3 -Excel -Out target/scale-pick
```

Use the `pick-` shapes with `-Carry`. See [results and commands](PICK.md).
The source is a SEQUENCE of M rows (`-Inputs`) and W columns (`-wW`,
default 1). The result has N rows (`-Readers`) and Q columns (`-tileQ`,
default 1). The row requests alternate A1 and A1+1. With a tile, a
horizontal vector requests columns 1 and 2 alternately. The formula
subtracts the expected numbers, flattens any tile with TOCOL and adds
a sequence and A1. Check B1 through B(N×Q) for the row number plus A1
as A1 changes from 1 to 2, back to 1 and again to 2.

* `pick-index` supplies the vectors to one INDEX. `pick-trim` first
  takes the top three rows and the one or two columns needed.
  `pick-flip` uses the trimmed input when A1 is 1 and the full input
  when it is 2. Add `-wW` for width, then optionally `-tileQ`.
* Without a tile, `pick-cut` takes just the first column and `pick-both`
  supplies an N-element vector of ones as column indices. Both accept
  `-wW`. For a single column, `pick-omit` omits the column argument
  and `pick-choose` uses CHOOSEROWS. Append `-same`, `-tail` or `-sweep`
  to single-column index or choose to repeat A1, request the last three
  positions or cycle through the source. A final `-row` turns these
  layouts sideways and transposes the result back, except for omit.
* With a tile, `pick-rows-wW-tileQ` selects rows then columns with
  CHOOSEROWS and CHOOSECOLS. `pick-cols-wW-tileQ` reverses the order.
  Append `-sweep` to either or to tiled index to advance through both
  dimensions. Row positions cycle every M−1 entries with a shift of A1−1.
  Column positions cycle every W entries.
* For the default alternating requests, append `-ref` or `-array` to
  index, trim, flip, choose, omit or the two nested selections.
  Use either a single column or a tile. These use a sparse range
  starting at D1 with or without adding zero (`-array` adds zero).
  Only the requested corner and the last cell are populated.

Use N from 4 to 32,768 and M from 4 to 65,536. For horizontal cases
both are limited to 16,384. W can be 1–9,999. Tiles require W and Q
from 2 to 9,999. M×W must be at most 65,536, N×Q at most 32,768
and their product at most 67,108,864.
