# A valid 33rd recalculation wave fails the workbook check

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc test tooling**

On clean master `8404e2875` both chains calculated 2 in A4. Four fresh comparisons and 475 model comparisons passed, none left out.

## Original failure

The workbook fuzzer flags a scheduler fault when a chain of 33 arrays expands. The last reader shows the correct 2. The warning is a false alarm in `modelled`. It also occurs on four of the eight `gc-wave-*` scenarios in the engine corpus.

## Reproduce

From the repository root with Bash and jq:

```sh
bash docs/reviews/codex/cases/wave-limit.sh
```

The [test](cases/wave-limit.sh) takes just the first edit of [33 arrays](../../../crates/calc-host/tests/fixtures/engine/gc-wave-backward-33/scenario.json) and its [32-array control](../../../crates/calc-host/tests/fixtures/engine/gc-wave-backward-32/scenario.json). Clear the zero below the rightmost `=SEQUENCE(2)`. Each array to its left grows from one cell to two when the neighbour's second cell reaches 2. A4 reads A2.

Both A4 values match the [recorded 2](../../../crates/calc-host/tests/fixtures/engine/gc-wave-backward-33/excel.json) at step 1 (`n:4000000000000000`, Excel for Windows 16.0.20729.20116). Both `fresh` checks pass. With 32 arrays `modelled` passes 234 comparisons. With 33 it exits 1 after 238 comparisons, none left out: `more waves than the limit, at step 237`. Removing A4 also removes the warning at 33. At 34 even the case without A4 fails. The 34-array forward and spill-reference controls pass.

**Expected:** the checker accepts the extra wave the engine allows, or counts an unsupported trace as left out. The [documented check](../../design/workbook-fuzzer.md#models-and-proofs) applies to every case. The [engine summary](../../../crates/calc-host/tests/fixtures/engine/summary.json) at the tested revision reports 1,440 of 1,440 formula readings matched across those eight workbooks.

## Where the limits differ

`crates/calc-engine/src/recalc.rs:120–129,7563` allows the number of spill bindings plus two waves, with a minimum of 32 and a maximum of 1,024. `tools/workbook-cases/src/fuzz/waves.rs:14–15,55–74,298–300` assumes at most 30 spills and rejects wave 33 unconditionally. The assumption does not hold for accepted scenario files. Check skipped rounds and the exported trace configuration too (`waves.rs:179,308–325`). I did not run the separate TLA+ checker.

Reproduced on a clean isolated Linux x86-64 build of master `96f49e65d2970fbb3057bd5bbf91e5ff635dfc2e`, Rust 1.94.1, automatic calculation, iteration off, deterministic inputs. Reviewed `19cbecd1f`. Checked both trackers, prior reports and `known.tsv`. The repeated rounds in dc-v3ikr.34 and the circular wait in dc-icngx are different.
