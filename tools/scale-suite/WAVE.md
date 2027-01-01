# The cost of spills that never fill a second cell

For 4,096 independent formulas that each try to fill three cells, DNA
took **862 ms** to recalculate a sheet of #SPILL! errors. Switching
the same anchors to #N/A took **93 ms** in a matched workbook. Excel
took **28 ms** and **4 ms** respectively. No formula ever filled the
adjacent cell, even during recovery.

[Fixture definitions](README.md#blocked-spills-and-linked-arrays) · [145 configurations and 435 paired trials](wave-bcb661bf9.csv)

## Block, recover, block again

Every C formula reads A1. When A1 is 1, `denied3` attempts a horizontal
SEQUENCE of three ones. A literal in E blocks it. The `error` control
selects NA() instead. When A1 is 2 both return a one-cell SEQUENCE
containing 2. Each B formula checks its own C value or error type and
the blank D. Both tests have two formulas per row and one error per
row during full calculation.

| Rows | DNA full #SPILL! ms | DNA full #N/A ms | DNA recovery ms | DNA reblock ms | Excel full #SPILL! ms | Excel full #N/A ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 5.10 | 2.78 | 3.64 | 4.92 | 1.95 | 1.27 |
| 256 | 10.75 | 5.88 | 6.45 | 10.93 | 5.14 | 6.80 |
| 512 | 30.23 | 11.44 | 14.10 | 29.21 | 4.22 | 1.43 |
| 1,024 | 77.82 | 23.90 | 30.55 | 82.77 | 13.69 | 4.25 |
| 2,048 | 263.60 | 48.78 | 51.20 | 259.96 | 12.18 | 2.09 |
| 4,096 | 862.16 | 93.18 | 100.56 | 893.14 | 27.82 | 3.91 |

Across the last three doublings from 512 to 4,096, DNA full calculation
grew 28.5× for denied requests and 8.1× for #N/A. Excel grew 6.6× for
denied requests. The 256 and 1,024 runs had higher Excel timings,
including on the #N/A control. Treat these as observed growth rates.

Starting with all 4,096 rows recovered (`denied3-flip`) gave a full
calculation of 87 ms. Blocking, recovering and blocking again took
883, 110 and 900 ms. The first blocking write included just 5 ms of
dispatch. DNA peak private memory was 42.3 MiB for `denied3` and
34.8 MiB for `error`. The recurring cost is mostly time after dispatch.

## Vary the number of possible producers

With 2,048 errors in every workbook, replacing one #N/A with #SPILL!
left full calculation at 48.7 ms. Blocking the first quarter took
102 ms, the first half 155 ms, the last half 182 ms, alternating rows
148 ms and all rows 264 ms. With every row blocked at E, increasing
requested width from 3 to 4, 64 and 256 gave 264, 267, 290 and 319 ms.
The number of blocked rows had much more effect than the width.

Holding the number of blocked requests at **512** while increasing
the total dynamic formulas in C from 512 to 1,024 and 2,048 raised
the full calculation cost above the matching all-#N/A control by
19, 28 and 53 ms. These are differences of medians for `denied3`,
`half` and `quarter` against `error` at each size.

To probe why, keep 2,048 rows and use exactly the same formulas in
each pair. Only the non-blocked rows change how their C formula is
stored. The plain version uses a normal formula and the marked version
adds dynamic array metadata. Both compute `IF(IFERROR($A$1=2,0),2,NA())`.
The zero-blocker pair measures the cost of the metadata by itself.

| Blocked rows | DNA full plain ms | Marked ms | DNA reblock plain ms | Marked ms | Excel full plain ms | Marked ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| None | 39.93 | 59.49 | 43.12 | 60.37 | 2.09 | 2.63 |
| First quarter | 79.73 | 108.10 | 69.15 | 114.73 | 5.24 | 5.32 |
| First half | 120.13 | 170.14 | 109.38 | 158.32 | 6.61 | 8.79 |
| Last half | 106.99 | 168.62 | 109.66 | 168.64 | 8.22 | 8.14 |

There is a specific source lead. DNA records a
[reservation for a blocked region](../../crates/calc-engine/src/recalc.rs#L9869).
The [reservation check](../../crates/calc-engine/src/contract.rs#L1778)
gets a producer version before testing for a literal obstruction.
[Producer enumeration](../../crates/calc-engine/src/contract.rs#L1688)
takes [all spill bindings](../../crates/calc-engine/src/state.rs#L292)
and [filters them while finding a maximum](../../crates/calc-engine/src/contract.rs#L1732).
That path can visit S bindings for each of K reservations even when
a literal prevents every spill. With K = S = 4,096 that is 16,777,216
candidate visits for one pass. The visit count is a prediction from
source. Profiling this path would help distinguish its
contribution from collision checks and dynamic dependency maintenance.

## Linked arrays and recovery

The [34-link backward spill case](../../crates/calc-host/tests/fixtures/engine/gc-wave-backward-34-input/scenario.json)
suggested checking both directions of propagation. Four chains of 128
formulas grew from one column to two in 31.25 ms when each formula read
the preceding spill tail and 51.3 ms running upward. The repeated edit
gave 30.4 and 51.4 ms. Reading the preceding anchor took 34.9 and
34.0 ms. Keeping two columns filled throughout took 33.95 ms for the
upward tail. Excel took 27.5 and 29.0 ms for the first tail expansion
and 3.75 ms for the fixed upward tail.

Starting wide with two chains of 128 and restoring the wide state after
a blocked request took DNA 19.4 ms downward and 29.3 ms upward. Excel
took 26.3 and 22.2 ms. This direction effect was smaller than the cost
of many independent blocked requests. All checks passed, including
clearing old tails and restoring the correct error or values.

## Reproduce

Run from the repository root in PowerShell 7 on Windows. Each command
uses a fresh folder. The CSV batches follow this order.

```powershell
cargo build --locked --profile perf -p xtask-harness
$options=@{Wave=$true; Runs=3; PrivateMiB=768; Excel=$true}
& ./tools/scale-suite/run.ps1 @options -Shapes 'scalar,error,denied3,denied3-flip,independent,blocked-independent,blocked-independent-flip' -Depth 1 -Chains '128,512,2048'
& ./tools/scale-suite/run.ps1 @options -Shapes 'one,quarter,half,last,even' -Depth 1 -Chains '512,2048'
& ./tools/scale-suite/run.ps1 @options -Shapes 'denied4,denied64,denied256' -Depth 1 -Chains '128,512,2048'
& ./tools/scale-suite/run.ps1 @options -Shapes 'anchor,tail,anchor-up,tail-up,hash,hash-up,fixed-anchor,fixed-tail-up,blocked-anchor,blocked-tail-up' -Depth '8,32,128' -Chains '1,4'
& ./tools/scale-suite/run.ps1 @options -Shapes 'tail-flip,tail-up-flip,blocked-tail-flip,blocked-tail-up-flip,blocked-anchor-up-flip,blocked-anchor-flip' -Depth '32,64,128' -Chains 2
& ./tools/scale-suite/run.ps1 @options -Shapes 'error,denied3,denied3-flip' -Depth 1 -Chains 4096
& ./tools/scale-suite/run.ps1 @options -Shapes 'error,denied3,half,quarter' -Depth 1 -Chains '256,1024'
& ./tools/scale-suite/run.ps1 @options -Shapes 'plain-error,marked-error,plain-quarter,marked-quarter,plain-half,marked-half,plain-last,marked-last' -Depth 1 -Chains '512,2048'
```

Captured on Windows x64 at checkout `bcb661bf9f3fe29a632c1571985a41aaf449e2c5`.
Reused the native perf build from `a9c41e37cfdf41ab8c6c2525c00275a31d656a78`
with the edit cycle published in `bcb661bf9`. The tested engine and
evaluation sources were unchanged. Harness SHA-256
`E9CB981537550E335AD8AE2E4A4FF136C822D1C1F8F16A6BBD1D9531CF6FD9CB`.
DNA requested one worker. Guarded private Excel 16.0 build 20729
reported 16 calculation threads. Both read the same hash-checked files.

Times are medians of three trials. The CSV uses microseconds and bytes
and includes the observed calculation and edit ranges. Each DNA process
measured import, first calculation, full calculation, three edits and
saving separately. Edit times include dispatch. Peak private memory
covers the process through saved cache and reopened calculation checks.
Excel full timings include the COM call after warm-up. Edits include the
COM write with automatic calculation. Excel memory was not sampled.
Fixture generation and external checks are outside calculation timing.
The B formulas themselves run inside each calculation. DNA published
two results per row every time. This series measures calculation only.
