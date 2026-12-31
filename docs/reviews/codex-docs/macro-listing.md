# The recommended workbook listing prints the VBA source the agent guide says it won’t show

**Confusion — a workbook review can include code the reader did not expect to share.** Linux CLI v0.3.0 at `f1f21a8a`, agent instructions and fixture at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the Linux command-line tarball as in `docs/guide/LINUX.md`. Copy `apps/dnacalc/tests/fixtures/userforms/sheet-buttons.xlsm` to a fresh folder as `book.xlsm`.
2. Read “More than cells” in `deploy/agent-skill/dnacalc/SKILL.md`, then use its workbook listing command with this file. Run `dnacalc text book.xlsm`.
3. Run `dnacalc text book.xlsm --json`. Look past the three fruit cells in the lines array. Leave macros off throughout.

**Observed** — Both outputs give the modules and VBA source. They include the bodies of Clicked and Quick, down to `Range("A3").Value2 = Application.Caller`. Even the private module declaration appears. The CLI help correctly lists VBA code among the outputs. These commands only printed locally.

**Expected** — The agent guide says the program “does not show or change their code”. Readers should be told that the text listing and hence the suggested Git comparison include VBA source. Someone needing just cell values can use `get` with explicit addresses. No evidence here that listing the source runs or changes it.

**Reproduction** — 2/2 independent folders and fresh command processes for each output format.
