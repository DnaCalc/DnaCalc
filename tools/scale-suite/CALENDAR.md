# Working days, shared holidays and date limits

[Generator](calendar.ps1) · [Parameters](README.md#working-days-and-holidays) · [All medians and ranges](calendar-601581c5e.csv)

The slowest DNA repeat in this sweep came from converting a shared
holiday list inside MAP. A second cost appears even without holidays.
WORKDAY walks the dates, including complete weeks. One extra day in a
request that already exceeds the date limit can bypass that walk.

Tables give medians of three trials in milliseconds. **Repeat** is the
second edit from 1 to 2 after restoring 1. N counts results. M counts
holiday entries in the first section and weeks thereafter. Each pair
used identical workbook bytes. Small Excel values include COM overhead.

## One changing holiday

Only C1 changes in response to A1. It moves from Tuesday to Monday,
changing Monday's next working day from Wednesday to Tuesday. The
NETWORKDAYS version counts Tuesday alone. The rest of C contains
dates far beyond the query. Compare numeric serials (`live`) with
the same serials as decimal strings (`numeric`).

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-numeric-vector` | 64 | 16 | 1.21 | 1.32 | 1.11 | 1.84 |
| `work-numeric-vector` | 64 | 256 | 10.22 | 5.13 | 10.15 | 4.25 |
| `work-numeric-vector` | 64 | 2048 | 69.82 | 11.41 | 70.82 | 9.28 |
| `work-live-vector` | 64 | 16 | 0.64 | 1.68 | 0.59 | 2.77 |
| `work-live-vector` | 64 | 256 | 1.92 | 5.61 | 1.95 | 2.67 |
| `work-live-vector` | 64 | 2048 | 14.90 | 9.74 | 13.41 | 9.19 |
| `work-numeric-vector` | 32 | 256 | 5.39 | 14.10 | 5.60 | 2.62 |
| `work-numeric-vector` | 128 | 256 | 20.89 | 3.13 | 20.57 | 6.27 |
| `work-numeric-vector` | 512 | 256 | 76.02 | 10.05 | 94.05 | 10.64 |
| `work-live-vector` | 4096 | 32 | 33.33 | 13.32 | 32.35 | 14.06 |
| `work-numeric-vector` | 4096 | 32 | 120.04 | 11.37 | 102.70 | 12.14 |
| `work-numeric-once` | 4096 | 32 | 10.29 | 7.12 | 9.48 | 3.18 |

At 64 results and 2,048 entries, changing numbers to decimal strings
raises the DNA vector repeat from **13.41 to 70.82 ms**. Excel moves
from **9.19 to 9.28 ms**. With 256 text entries, increasing results
16× from 32 to 512 raises DNA time 16.8×. At 64 results, increasing
entries 8× from 256 to 2,048 raises time 7.0×. This is consistent
with reading the list per result. It does not prove an asymptotic bound.

Even at 4,096 results and just 32 holidays, the DNA repeat
takes 102.70 ms versus 9.48 ms for one scalar WORKDAY plus SEQUENCE.
That control exploits identical queries. The next comparison retains
all 64 calls and changes where the conversion happens.

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-coerce-vector` | 64 | 2048 | 13.48 | 10.08 | 13.02 | 8.80 |
| `work-coerce-map` | 64 | 2048 | 164.02 | 50.65 | 164.45 | 49.81 |
| `work-cached-map` | 64 | 2048 | 13.67 | 13.36 | 12.65 | 12.81 |
| `net-cached-map` | 64 | 2048 | 13.54 | 14.61 | 11.45 | 14.73 |
| `work-numeric-map` | 64 | 2048 | 87.09 | 35.39 | 83.85 | 35.68 |
| `work-live-map` | 64 | 2048 | 16.07 | 10.29 | 15.29 | 10.52 |
| `net-numeric-map` | 64 | 2048 | 71.56 | 43.01 | 74.62 | 40.82 |
| `net-live-map` | 64 | 2048 | 16.26 | 12.79 | 16.40 | 12.77 |
| `work-numeric-cells` | 64 | 2048 | 71.74 | 7.36 | 70.53 | 6.54 |
| `work-numeric-once` | 64 | 2048 | 1.72 | 11.39 | 1.69 | 3.52 |
| `work-live-cells` | 64 | 2048 | 10.90 | 3.28 | 10.79 | 3.56 |

Inside MAP, passing `C1:C2048+0` to WORKDAY costs **164.45 ms** on
repeat. Binding that expression once with LET outside MAP costs
**12.65 ms**, a 13× difference. Excel drops from 49.81 to 12.81 ms
on the same change. The direct DNA vector with +0 takes
13.02 ms. The MAP repeat ranges were 158.34–172.34 and 12.51–14.92 ms.
Median DNA edit dispatch was only 0.14 and 0.11 ms respectively.
Median private peaks were 3.93 and 3.50 MiB across the entire process.

A range of numeric cells also costs time even without
conversion. The [holiday reader](../../crates/calc-func/src/catalogue/dates.rs#L150)
constructs a fresh ordered set per call. These measurements include
argument evaluation and set construction. They cannot assign all
the difference to parsing.

### Distinct, repeated and missing holidays

Here A1 shifts the start date. No holiday affects the answer. The
first query asks for just one working day. The zero-day version can
[return before reading the list](../../crates/calc-func/src/catalogue/dates.rs#L253).

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-future-cells` | 64 | 8192 | 44.32 | 8.99 | 44.19 | 10.90 |
| `work-future-vector` | 64 | 8192 | 67.30 | 28.15 | 62.59 | 32.18 |
| `work-future-once` | 64 | 8192 | 1.52 | 2.60 | 1.40 | 3.00 |
| `work-repeat-vector` | 64 | 8192 | 24.60 | 33.69 | 23.10 | 31.53 |
| `work-past-vector` | 64 | 8192 | 67.71 | 31.17 | 59.86 | 33.84 |
| `work-sparse-vector` | 64 | 8192 | 0.56 | 31.70 | 0.43 | 32.61 |
| `zero-future-vector` | 64 | 8192 | 0.41 | 3.25 | 0.34 | 1.88 |
| `net-future-vector` | 64 | 8192 | 67.55 | 44.13 | 68.34 | 41.77 |
| `work-live-cells` | 128 | 4096 | 35.66 | 5.65 | 36.13 | 5.45 |
| `work-copies-cells` | 128 | 4096 | 10.18 | 6.75 | 8.25 | 7.03 |
| `work-live-vector` | 128 | 4096 | 64.75 | 31.69 | 69.03 | 31.09 |
| `work-copies-vector` | 128 | 4096 | 33.02 | 29.54 | 27.72 | 28.53 |

DNA repeat time drops from 62.59 ms for a dense future list to
23.10 ms for one repeated date, then to 0.43 ms for only two populated
endpoints. Excel takes about 32 ms in all three cases. Separate cells
with a moving holiday also show the cost of distinct entries. The
`copies` control still moves C1 and repeats only the irrelevant tail.

## Moving across whole weeks

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-weeks-vector` | 64 | 16 | 0.46 | 3.05 | 0.45 | 2.09 |
| `work-weeks-vector` | 64 | 256 | 0.87 | 5.58 | 0.82 | 7.78 |
| `work-weeks-vector` | 64 | 2048 | 3.42 | 30.78 | 3.45 | 33.85 |
| `work-weeks-vector` | 64 | 8192 | 12.29 | 117.92 | 12.23 | 105.29 |
| `jump-weeks-vector` | 64 | 16 | 0.53 | 1.99 | 0.51 | 4.42 |
| `jump-weeks-vector` | 64 | 256 | 0.49 | 2.03 | 0.40 | 16.61 |
| `jump-weeks-vector` | 64 | 2048 | 0.61 | 2.03 | 0.55 | 2.30 |
| `jump-weeks-vector` | 64 | 8192 | 0.48 | 3.81 | 0.45 | 10.83 |
| `net-weeks-vector` | 64 | 16 | 0.63 | 1.73 | 0.59 | 1.79 |
| `net-weeks-vector` | 64 | 256 | 0.60 | 2.78 | 0.51 | 2.76 |
| `net-weeks-vector` | 64 | 2048 | 0.57 | 3.45 | 0.51 | 3.19 |
| `net-weeks-vector` | 64 | 8192 | 0.64 | 2.34 | 0.61 | 2.69 |
| `work-weeks-cells` | 64 | 8192 | 15.01 | 15.42 | 13.35 | 13.36 |
| `work-weeks-map` | 64 | 8192 | 14.18 | 116.93 | 12.39 | 116.86 |
| `work-weeks-once` | 64 | 8192 | 0.47 | 6.69 | 0.34 | 4.35 |
| `work-weeks-cells` | 512 | 1024 | 17.82 | 13.09 | 16.40 | 12.80 |
| `work-weeks-vector` | 512 | 1024 | 14.52 | 116.56 | 13.11 | 122.49 |

[WORKDAY](../../crates/calc-func/src/ported/date_kernels.rs#L553) advances
one calendar day at a time. With no holidays, moving directly to the
last week and calling WORKDAY for five days gives the same endpoints.
At 8,192 weeks the DNA vector repeat falls from 12.23 to 0.45 ms.
[NETWORKDAYS](../../crates/calc-func/src/ported/date_kernels.rs#L584)
counts complete weeks directly. It answers a different question and
serves as a distance control. Excel also slows with distance and was
slower on these long vector offsets. Its 64 individual formulas came
much closer to DNA than its single spill did.

At 512 results over 1,024 weeks, requesting four DNA workers instead
of one gave 17.11 versus 16.40 ms for cells and 15.05 versus 13.11 ms
for the spill. These trials showed no clear benefit. The CSV also
covers reverse offsets, edits to the distance, switching between zero
and long offsets, weekend masks with one, five or seven working days,
and varying the holiday count independently of distance.

### When weeks and holidays grow together

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-weeks-vector` | 64 | 2048 | 3.69 | 32.40 | 3.63 | 29.15 |
| `work-weeks-vector-h1` | 64 | 2048 | 4.29 | 32.70 | 4.70 | 34.62 |
| `work-weeks-vector-h16` | 64 | 2048 | 5.38 | 48.58 | 5.12 | 55.16 |
| `work-weeks-vector-h256` | 64 | 2048 | 6.98 | 380.59 | 7.66 | 334.11 |
| `work-weeks-vector-h4096` | 64 | 2048 | 39.16 | 4697.78 | 41.50 | 4523.89 |
| `jump-weeks-vector-h4096` | 64 | 2048 | 31.90 | 16.09 | 31.16 | 16.33 |
| `net-weeks-vector-h4096` | 64 | 2048 | 29.91 | 19.12 | 28.42 | 17.11 |
| `work-weeks-vector-h4096` | 64 | 64 | 33.97 | 178.90 | 37.07 | 143.80 |

With 4,096 future dates at 2,048 weeks the DNA vector still took
31.16 ms after jumping to the last week, down from 41.50 ms. Excel
showed a much larger interaction between offset and holiday count.
Its repeat took 4,523.89 ms, dropping to 16.33 ms with the jump.
All 4,096 holidays lie beyond even the farthest target. The suite
bounds the product of readers, weeks and holiday entries for this
reason.

## Adjacent offsets with the same error

Let K = M + the row index. Start K weeks short of serial 2958465.
The last valid offset is 5K workdays. Check ERROR.TYPE = 6 for
5K + 1, 7K − 1, 7K and 7K + 1. The last two rows of the table start at serial
7K and subtract 7K or 7K + 1 working days.

| Case | N | M | DNA full | Excel full | DNA repeat | Excel repeat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `work-edge-vector` | 32 | 8192 | 7.53 | 66.36 | 6.52 | 57.08 |
| `work-invalid-vector` | 32 | 8192 | 6.83 | 59.43 | 6.95 | 55.06 |
| `work-below-vector` | 32 | 8192 | 6.32 | 77.00 | 5.96 | 77.43 |
| `work-limit-vector` | 32 | 8192 | 6.58 | 85.44 | 6.69 | 80.33 |
| `work-over-vector` | 32 | 8192 | 0.43 | 0.94 | 0.38 | 1.28 |
| `work-low-vector` | 32 | 8192 | 6.92 | 79.44 | 7.07 | 74.08 |
| `work-lower-vector` | 32 | 8192 | 0.60 | 1.14 | 0.43 | 1.15 |

The [initial bounds check](../../crates/calc-func/src/catalogue/dates.rs#L253)
uses calendar days. At 7K the initial target still fits, and the walk
eventually exits the date range. At 7K + 1 the check rejects the
request immediately. Both engines show this drop. The flip batch
crosses the boundary both ways
on the same workbook. DNA took 7.33 ms on restore and 0.45 ms on
repeat for `work-toggle-vector`. Reversing the switch gave 0.49 and
7.03 ms. Both branches returned the expected error throughout.

## Date text

A separate small test found a reproducible refusal in the default
DNA benchmark host. C1 is `IF($A$1=1,"2014-12-30","2014-12-29")`.
Use C1 alone or include a second, distant ISO date. Each shape ran
three times at each size with four results.

| Shape | DNA result at first calculation | Excel passes |
| --- | --- | ---: |
| work-iso-cells, work-iso-vector | 12 refusals at WORKDAY argument 2 | 12 |
| net-iso-cells | 6 refusals at NETWORKDAYS argument 2 | 6 |
| intl-iso-cells, netintl-iso-vector | 12 refusals at INTL argument 3 | 12 |
| work-convert-vector | 6 refusals at addition argument 0 | 6 |
| work-numeric-cells, work-live-cells | 12 passes | 12 |

Each refusal failed all four checks. B1 reported `NotModeled` with
`NotImplemented` and the indicated zero-based argument. The
[text coercion rule](../../crates/calc-func/src/kernel.rs#L149)
requires locale information for date text. This may reflect missing
host context. The results do not establish a wrong numeric value or
predict behavior in a host with a configured locale.

Run this separately, three times with fresh output directories.
Expect a nonzero exit and see `failures.jsonl`. The normal Excel
stage only replays native successes. For this check we independently
replayed the identical files through the guarded Excel runner,
including the 36 refused trials. All 48 passed through the repeat edit.
These checks are excluded from the timing CSV.

```powershell
./tools/scale-suite/run.ps1 -Calendar -Shapes 'work-iso-cells,work-iso-vector,net-iso-cells,intl-iso-cells,netintl-iso-vector,work-convert-vector,work-numeric-cells,work-live-cells' -Readers 4 -Inputs '1,2' -Runs 1 -Seconds 20 -PrivateMiB 768
```

## Measurement and reproduction

Windows checkout `601581c5e`, optimized perf binary from
`779a7e586` with matching calculation and benchmark paths. The reused
binary predates unrelated host history and RTD changes. No undo or
live data feeds here. SHA-256
`ACC9E98F8A8E289BC59A373699E80B62F8F3AF9E0A111535E1480CC065FF3CE1`.

The 13 batches contain 225 points, 222 distinct settings and 66 shapes.
All 675 pairs passed with one requested DNA worker and Excel 16.0
build 20729 reporting 16 threads. The four-worker DNA replay added
36 trials of the readers batch. Each DNA trial used a fresh process.
The Excel timing batches shared one guarded private session. The
commands below start a separate session per batch. Use new output
directories and follow the [suite instructions](README.md).

Each B result must equal its one-based row plus A1 after first and
full calculation and after A1 changes to 2, back to 1, then to 2.
DNA checks formula publications, saved values and recalculation after
reopen. Excel checks the cell below B stays empty. Checks are outside
the calculation timers. Excel open may calculate. The CSV separates
open, first or warmup, full, edits and DNA save. DNA dispatch is
included in edit times. Private and working set peaks cover the DNA
process including checks and save. Maximum private peak across all
timed DNA runs was 9.42 MiB. No Excel memory or navigation
timings were taken. These are observations on one machine.

```powershell
cargo build --locked --profile perf -p xtask-harness
function Invoke-CalendarBatch($Id,$N,$M,$Shapes){
    ./tools/scale-suite/run.ps1 -Calendar -Shapes $Shapes -Readers $N -Inputs $M `
        -Runs 3 -Seconds 20 -PrivateMiB 768 -Excel -Out "target/calendar-$Id"
}
Invoke-CalendarBatch distance '64' '16,256,2048,8192' 'work-weeks-vector,work-weeks-cells,work-weeks-map,work-weeks-once,jump-weeks-vector,net-weeks-vector'
Invoke-CalendarBatch direction '64' '128,4096' 'work-reverse-vector,intl-reverse-vector,net-reverse-vector,work-offset-vector,work-on-vector,work-off-vector'
Invoke-CalendarBatch masks '64' '64,1024,4096' 'work-weeks-vector,intl-weeks-vector,one-weeks-vector,seven-weeks-vector,netintl-weeks-vector'
Invoke-CalendarBatch readers '16,128,512' '1024' 'work-weeks-cells,work-weeks-vector,jump-weeks-vector,net-weeks-vector'
Invoke-CalendarBatch table '64' '16,256,2048,8192' 'work-future-cells,work-future-vector,work-future-once,work-repeat-vector,work-past-vector,work-sparse-vector,zero-future-vector,net-future-vector'
Invoke-CalendarBatch live '128' '32,512,4096' 'work-live-cells,work-copies-cells,work-live-vector,work-copies-vector,work-live-once,net-live-cells,net-live-vector,net-live-once'
Invoke-CalendarBatch text '64' '16,256,2048' 'work-numeric-cells,work-numeric-vector,work-numeric-map,work-numeric-once,work-live-cells,work-live-vector,net-numeric-vector,net-live-vector'
Invoke-CalendarBatch wide '32,128,512' '256' 'work-live-vector,work-numeric-vector,work-numeric-once,net-numeric-vector,net-live-vector'
Invoke-CalendarBatch mass '4096' '32' 'work-live-vector,work-numeric-vector,work-numeric-once,net-numeric-vector,net-live-vector'
Invoke-CalendarBatch depth '64' '64,2048' 'work-weeks-vector,work-weeks-vector-h1,work-weeks-vector-h16,work-weeks-vector-h256,work-weeks-vector-h4096,jump-weeks-vector-h4096,net-weeks-vector-h4096'
Invoke-CalendarBatch bounds '32' '32,1024,8192' 'work-edge-vector,work-invalid-vector,work-below-vector,work-limit-vector,work-over-vector,work-low-vector,work-lower-vector'
Invoke-CalendarBatch flip '32' '8192' 'work-toggle-cells,work-swap-cells,work-toggle-vector,work-swap-vector,intl-toggle-vector,intl-swap-vector,work-toggle-map'
Invoke-CalendarBatch convert '64' '128,2048' 'work-coerce-vector,work-cached-vector,work-coerce-map,work-cached-map,net-coerce-vector,net-cached-map,work-numeric-map,work-live-map,net-numeric-map,net-live-map'
./tools/scale-suite/run.ps1 -Calendar -Shapes 'work-weeks-cells,work-weeks-vector,jump-weeks-vector,net-weeks-vector' -Readers '16,128,512' -Inputs '1024' -Threads 4 -Runs 3 -Seconds 20 -PrivateMiB 768 -Out target/calendar-four
```
