# A failed model run passes comparison with old answers

**Open · 2026-12-29 · DNA Calc test tooling**

When a run fails before opening the workbook, `model-drive run` reports the failure correctly. If the same output folder held an earlier successful run, `model-drive compare` reports a match and exits 0. A person comparing the saved results later can mistake the old answers for evidence about the new build. I did not see a wrong worksheet calculation or establish that any published results were affected.

## Reproduce

From the DnaCalc root on Linux with Bash and jq:

```sh
cargo build --locked --config 'profile.dev.package."*".opt-level=0' -p model-drive -p calc-hosting-ffi
bash docs/reviews/codex/cases/failed-rerun.sh target/debug
```

The [case](cases/failed-rerun.sh) copies the project's [uncalculated workbook](../../../crates/calc-host/tests/fixtures/uncalculated/xlsxwriter.xlsx). It observes only B1, `=A1*3`. With the library present, changing A1 from 2 to 5 gives 6 then 15. The driver keeps two cell readings and one repetition digest. Run the same case with the library unavailable, once in a new folder and once in the previous output folder. Both runs exit 1 and record exactly one failed attempt in `total.times.json`.

| Compared with the good run | Reported answers | Compare exit |
|---|---|---:|
| Another successful run | all 3 the same | 0 |
| Failed run, new folder | missing | 1 |
| Failed run, reused folder | all 3 the same | 0 |

**Expected:** neither failed run can supply answers. Both comparisons should fail. The [driver's contract](../../../tools/model-drive/README.md) is to compare two runs. Its [test](../../../tools/model-drive/src/compare.rs#L99-L104) explicitly counts a missing answer as a difference. The script exits 1 on the false pass. The same problem gave `all 154 the same` on the generated `loan-s` workbook with two repetitions. The reused TSV was byte-for-byte identical to the successful one. A successful third repetition instead made comparison flag 54 differences, and returning to two matched again.

## Where the results separate

`tools/model-drive/src/run.rs:276–303` writes the new times record even on failure but only writes answers when a round succeeded. The old TSV remains. `tools/model-drive/src/compare.rs:63–92` takes the case name from the times file, decides equality from the TSVs, and uses the times records only for the timing columns. Check the saved Markdown report and partially successful multi-round cases too. The system comparison in `tools/xtask/src/systems.rs:471–477` separately requires `run` to exit 0.

Reproduced on a clean isolated Linux x86-64 build of master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Rust 1.94.1, route `lib`, default processor and thread settings, one repetition, one round, no add-ins or macros, no random input. Reviewed `9ae7ce05d`. Checked both trackers and prior reviews. The XLL timing exception in dc-f4ueu.13 does not apply.
