# Scaling findings on 68d3e9c28

The [next round](AGGREGATES.md) covers reuse of repeated totals and
the cost of excluding nested subtotals in sparse ranges.

The standout problem is a small edit alongside many independent spills. The same
number of outputs in one spill behaves very differently. Two other probes
isolate slow cell lookup and navigation. All 51 configurations passed three
paired repetitions each, with no incorrect outputs, stale spill cells, wrong
jump destinations or resource stops in these five sweeps.

[Run the suite](README.md) · [Medians for every point](medians-68d3e9c28.csv)

## One dependent gets slower as unrelated spills accumulate

In `strips`, each row has its own SEQUENCE starting at B. Changing A2 only
feeds B1. DNA published one change on every local edit. Times below are ms.

| Four-column strips | DNA local edit | Of which ordering step | Excel local edit | DNA full | Excel full |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 256 | 2.25 | 1.54 | 2.66 | 14.9 | 1.13 |
| 1,024 | 16.4 | 15.8 | 2.81 | 138 | 1.65 |
| 4,096 | 365 | 364 | 5.17 | 2,382 | 3.78 |

Across 16× as many strips the ordering step grew about 237×, close to quadratic
over this interval. At 4,096 strips all three local edits took 315–434 ms.
The same 16,384 results from a single SEQUENCE took 0.69 ms for the local edit,
and the scalar grid took 0.79 ms. Full calculation also deteriorated, but
most of its cost at 4,096 strips was in evaluation and publication.

The [zero-evaluation step](../xtask-harness/src/bench.rs#L378) includes
preparation in [host recalculation](../../crates/calc-host/src/recalc.rs#L124).
That timing narrows the search for the small edit. It does not identify the
specific loop or establish that full calculation has the same cause.

Holding 2,048 SEQUENCE formulas fixed isolated the effect. The local edit
took 0.61 ms at width 1, 61.10 ms at width 2 and 61.23 ms at width 16.
Even the equal-output pair of 2,048 × 1 and 1,024 × 2 took 0.61 and 14.19 ms.
[One-element results take the scalar path](../../crates/calc-engine/src/recalc.rs#L11244).
The useful dividing line here is whether each formula produces a multi-cell
spill. Once it does, increasing the width eightfold barely affected this edit.

## One more column changes the cost of reading the last four cells

Project B3:B6, then the last four outputs in column B. Leave the requested
ranges unchanged while widening each row by one cell. DNA times are µs.

| Rows of independent spills | 255 columns, last four | 256 columns, last four | 256 columns, first four |
| ---: | ---: | ---: | ---: |
| 16 | 2.02 | 3.56 | 1.92 |
| 64 | 2.59 | 21.79 | 3.87 |
| 256 | 3.50 | 64.59 | 2.16 |

At 256 rows the tail times separated in all repetitions, 2.72–4.73 µs
versus 44.48–106.05 µs. A single 256 × 256 SEQUENCE took 1.72 µs for the
same tail read. The absolute cost is small. Repeated projections near the
bottom of a large collection of wide spills are the concern.

The [spill index](../../crates/calc-engine/src/spill.rs#L297) uses blocks of
64 rows × 4 columns. A strip beginning in B occupies 64 blocks through IV,
then 65 through IW. [Insertion](../../crates/calc-engine/src/spill.rs#L343)
puts that larger rectangle in a sheet-wide set. [Lookup](../../crates/calc-engine/src/spill.rs#L390)
searches it for a covering rectangle. [Projection](../../crates/calc-host/src/project.rs#L271)
asks for this information per calculated cell. That switch fits the contrast
between the first and last rows.

Excel's two 256-row tail medians were 0.40 and 0.70 ms including COM. The
wide case's head read was 0.79 ms. COM noise swamps small differences here,
so this evidence comes primarily from DNA's paired reads and the source.

## A one-row jump depends on formulas outside the column

Ctrl+Down from A1 must stop at A2 in every workbook. None of the large
rectangle is in column A. For a scalar grid with four columns, increasing
the rectangle from 1,024 to 131,072 formulas raised DNA's median jump from
43 µs to 6.81 ms. At that largest size traversing 32,768 rows in column B
took 6.85 ms. Reading four values at the bottom took just 1.03 µs.

[The navigation code](../../crates/calc-host/src/navigation.rs#L74)
collects [occupied rectangles](../../crates/calc-host/src/state.rs#L1840)
before keeping the relevant line. The scalar grid contributes one area per
formula. A single spill contributes very few. Ctrl+End also scales with
the grid, from 2.52 to 146 µs. Its [used-area calculation](../../crates/calc-host/src/state.rs#L1481)
walks the model's cells.

At the three largest scalar grids Excel's short jump took 0.75–1.09 ms
including COM. With 786,432 outputs in one dynamic array, DNA's short
jump still took only 1.34 µs.

## Memory, recovery and controls

* The scalar grid's DNA peak private memory was 150, 294 and 582 MiB at
  32,768, 65,536 and 131,072 formulas. That looks roughly proportional
  over this range, with a substantial cost per formula. At 65,536 outputs
  one spill peaked at 15.9 MiB.
* At 786,432 outputs one spill peaked at 148 MiB. Shrinking the variable
  spill to half height took 156 ms and regrowing it took 249 ms in DNA.
  Excel took 171 and 175 ms respectively, including COM.
  The removed cells were empty and the original results and jump destinations
  returned in both engines.
* At 4,096 rows and four columns, three columns of direct readers, fixed-range
  INDEX and INDEX over B3# took 236, 298 and 353 ms respectively for a DNA full
  calculation. The latter two had higher setup and memory costs. The sweep
  did not show the steep growth seen for independent row spills.

## Reproduction and limits

Windows, optimized `perf` profile, [engine revision 68d3e9c28](https://github.com/DnaCalc/DnaCalc/commit/68d3e9c28207c9ec1c0960e315e6f7d79222f58f)
with this test harness. One requested DNA worker. Excel 16.0 build 20729
reported 16 calculation threads. The following batches ran sequentially.
Each line uses three repetitions and a separate private Excel session.

```powershell
cargo build --locked --profile perf -p xtask-harness
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Rows '256,1024,4096' -Columns 4 -Runs 3 -Seconds 30 -Excel -Out target/scale-base
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Shapes 'strips,spill' -Rows '16,64,256' -Columns '255,256' -Runs 3 -Seconds 45 -Excel -Out target/scale-edge
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Shapes strips -Rows '256,1024,2048' -Columns '1,2,16' -Runs 3 -Seconds 30 -Excel -Out target/scale-width
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Shapes grid -Rows '8192,16384,32768' -Columns 4 -Runs 3 -Seconds 45 -Excel -Out target/scale-grid
pwsh -NoProfile -File tools/scale-suite/run.ps1 -Shapes 'spill,resize' -Rows '16384,65536,196608' -Columns 4 -Runs 3 -Seconds 45 -Excel -Out target/scale-large
```

These are observations from one machine. Individual timings varied, especially
short COM calls. Compare scaling within an engine and against nearby controls.
The local edit includes the first edit's setup. Columns in the CSV are
independent medians, so phase medians need not sum to the total. Open has
different boundaries in each engine. Peak memory includes workbook creation
and checking in the DNA process. There is no comparable Excel memory reading.
Use these as investigation cases, not fixed timing thresholds.
