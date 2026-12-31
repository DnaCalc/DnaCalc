# Following the CLI help to run a macro with VM3 leaves it running under JIT

**Confusion when reproducing a macro problem.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The same help text is in `apps/dnacalc/src/lib.rs` at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Put the released CLI on PATH in a fresh folder. Copy `sheet-buttons.xlsm` from `apps/dnacalc/tests/fixtures/userforms/`. Its README describes the Go button. Create yes.json containing `{"msgbox":{"Go on?":6}}`.
2. Run `dnacalc --help`. The entry for `--vba-backend vm3|jit` says “default vm3”.
3. Run `dnacalc run sheet-buttons.xlsm --open --click Go A1 A2 --answers yes.json --macro-level guarded --json`. Read `macros.engine`.
4. Run the same command twice more, first appending `--vba-backend vm3` and then `--vba-backend jit`.

**Observed** — The three runs report **jit, vm3, jit**, in that order. All exit 0 with Go and 6 in A1 and A2. A tester comparing the default to explicit JIT would have exercised the same engine twice.

**Expected** — The help should describe which engine the Linux command uses when the option is omitted and tell readers to specify VM3 explicitly when they need it. The discrepancy is in the help. The choice of a default engine is already being discussed in dc-17aqo.3.

**Reproduction** — 2/2 fresh folders, each with a new copy of the original workbook and three independent CLI processes.
