# Adding the promised JSON flag prevents the local workbook server from starting

**Confusion for script authors.** Linux CLI `linux-v0.3.0` at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Unpack the Linux CLI and put it on PATH in an empty folder.
2. Read the commands in `docs/guide/LINUX.md` §2, including `dnacalc serve`, and the JSON advice just below. Both `docs/user/agents.md` and the linked agent instructions say every command accepts `--json`.
3. Run `dnacalc serve --json` and check `echo $?`.

**Observed** — The CLI prints `dnacalc serve: unknown option --json` and exits 2. No server starts. Without that option it prints a local address. I stopped the control server immediately.

**Expected** — Qualify the JSON guidance so readers know which commands produce a single report and that serve has its own startup options. The CLI help already groups JSON under workbook options.

**Reproduction** — 2/2 fresh directories and processes for the refusal.
