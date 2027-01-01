# AGENTS.md: how work is done in this repository

This is the DNA Calc re-implementation: one Cargo workspace for CalcFunc, CalcFml, CalcEngine,
CalcDoc and CalcHost, and the DNA Calc application. It is Excel only, and the Excel it matches is Excel for Windows on every platform (docs/design/MACOS_POLICY.md). The legacy
repositories (OxFunc, OxFml, OxCalc, OxDoc, DnaTreeCalc, DnaOneCalc and the others) are archived on
GitHub under `DnaCalc`: read-only inputs to port from, never to edit. Nothing here needs a checkout of OxFunc.

OneCalc is the internal name of the Formula Explorer. The standalone build is called
**DNA Calc - Formula Explorer**. It is a stripped build of DNA Calc using only the formula-only
host level (skin 0). The Formula Explorer is also a tool inside DNA Calc.

## Read first

- `docs/plan/BULK_PORT_PLAN.md`: the current plan, the work packages and how correctness is
  shown.
- `docs/plan/DNA_CALC_REIMPLEMENTATION_PLAN.md`: the architecture (libraries, layering, contracts).
  Its roll-out sections are superseded by the bulk-port plan.
- The tracker: `br ready`, then `br show <id>`.
- Before changing or calling a crate, read its `CONTRACT.md` when present.
- Before any work on how a function computes its answer (last bits, wrong values, choices such as
  ETS season detection), read `docs/research/last-bit-guide.md` and
  `docs/research/fuzz-playbook.md`. Excel's kernels are small programs someone typed: look for the
  one rule that explains the whole group, never a condition per failing row. The match count tests a
  finished idea and never steers the search. A rule lands only after fresh Excel answers that did not
  help choose it; if those do not improve, or the number of conditions keeps growing, the shape is
  wrong: stop and say so. Without Excel, add no new numeric rule.
- On a Mac, or for any work on the Mac version: `docs/plan/MAC_PLAN.md`, which starts from nothing.

## Workspace

| Directory | Packages |
|---|---|
| `crates/` | `calc-value`, `calc-catalogue` and `calc-func` (CalcFunc); `calc-fml` (CalcFml); `calc-doc-model`, `calc-xml` and `calc-doc` (CalcDoc; `calc-xml` is the XML reader and RibbonX grammar the add-in host reads too); `calc-engine` (CalcEngine); `calc-solver` (the Solver's methods, which know no cells); `calc-host` (CalcHost); `calc-addin-host` (the loaded add-in set both desktop applications share); `calc-surrogate-wire` (the add-in surrogate's message envelope); `calc-identity` (who a build is: name, updates, reports, folders, COM class; a fork changes its `this.rs`, we never do); `calc-vba-debug` (DNA Calc's host of the CalcVBA debug agent, native-only) |
| `apps/` | `dna-onecalc`; `dna-calc-preview` (DNA Calc's page: Classic and the other views on `dna-shell`, `dna-grid`, `dna-kit` and `dna-view-*`); `dna-calc-desktop` (DNA Calc with its own window: Windows, and Linux with `--features window`) and `dna-onecalc-desktop` (Windows); `dna-formula-ui` (the formula UI both show) and `dna-strand` (design tokens) |
| `platform/` | `calc-platform-desktop` (window, web view, dialogs, HTTP: WebView2 on Windows, WebKitGTK and WKWebView in `src/window/`; no product dependency), `calc-oracle-excel` (native-only adapters) |
| `tools/` | `calc-verdict` (capture records and the verdict path), `xtask` (repository tooling) |

- **Licence:** MIT; a new package uses `license.workspace = true`.
- **Portability:** each package declares `[package.metadata.dnacalc] portability` as `"portable"`
  or `"native-only"`. Portable packages build for `wasm32-unknown-unknown` and touch no
  `std::fs`, `std::process`, `std::os` or `std::net`. Native-only packages refuse to compile for
  wasm32.
- **Layering:** the layering rules in `tools/xtask/architecture.json` are checked mechanically, each night. A place that
  must break one is named there with its reason (`file_exceptions`, `package_exceptions`).
- **Clean room (owner, 2026-12-01; `docs/plan/CLEAN_ROOM.md`):** we learn Excel only through its
  documented public interfaces (COM object model, XLL SDK C API, Office.js, VBA, the UI, published
  file formats) and by observing from our own side of them. Never a debugger, breakpoint, tracer,
  hook or memory read on an Excel or Office process; never disassembly or decompilation; never an
  undocumented export or interface, even if discoverable; never anything from inside the install;
  an agent's recollection of Excel internals is not a source. Strike any plan step that needs one.
  The same holds for processors (x87 atlas, 2026-12-06): run instructions from our own programs and
  read the vendors' public manuals; never extract, dump or decrypt microcode or internal tables, never
  use debug or unlock modes, side channels or anyone else's dumps.
- **Language (owner, 2026-11-13):** product code is Rust. C or C++ appears only in test fixtures that stand
  in for third-party add-ins, and in calc-xll-shim's variadic `Excel12` export (stable Rust cannot define a
  C-variadic function). The COM projection is Rust (`crates/calc-com-host`, on the one object model,
  docs/architecture/OBJECT_MODEL.md); the C++ it replaced was removed on 2026-11-14.
- **Tooling language (owner, 2026-12-16; a preference, not a strict rule):** write our own tools in Rust or C#
  rather than Python. A new check or repeated job goes into `tools/xtask-harness` when it fits there. Existing
  Python tools move over gradually, when they need real work anyway; none is rewritten for its own sake. Python
  stays fine for a one-off experiment or where only its libraries do the job. This does not touch the product's
  support for Python add-ins (xlOil and others).

## Doing a work package

1. **Claim it.** Pick a package with `br ready` and read it with `br show <id>`. Claim it with
   `br update <id> --status in_progress --assignee <clone-name>`. Each lane works in its own full
   clone (`C:\Work\DnaCalc\DnaCalc-<lane>`) on master.
2. **Port in bulk.** Copy legacy code wholesale, then rename types and adapt it to the new APIs.
   Keep the layering and the one-evaluator rule. Leave behind the tree-reference language, the
   dual-profile model and OxCalc's consumer layer. Bring the legacy tests over wherever they
   still apply. The third-party numeric code in the legacy functions may be ported as is (owner
   ruling, 2026-10-23).
3. **Commit in working chunks.** Each commit:
   - starts with `git pull --no-rebase`;
   - passes `cargo xtask check` on the machine you work on (Windows or Linux), which does nothing for documents and
     chooses how much to test for the rest ("How lanes build");
   - is then pushed.

   The message starts with the bead ID and names the legacy repository, commit and paths it
   ported from. Several commits per package is normal.

   `--base <rev>` selects the change baseline. Run logs include ordered output
   and command timings.

   Launchers export `DNACALC_AGENT_LOG` as `<host>:<path>`. Commit with
   `git commit --trailer "Agent-Log: $DNACALC_AGENT_LOG"`; the light check warns about
   unpushed non-merge commits without this trailer. Keep work logs for at least 60 days.
   Find a commit's log with `git log --format='%h %(trailers:key=Agent-Log,valueonly)'`.

   A portable package's test runs natively and in the browsers: give it
   `#[cfg_attr(not(target_arch = "wasm32"), test)]` with
   `#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]`, and embed its data
   with `include_bytes!` in test code. A test that cannot (it drives Excel or the file system)
   keeps `#[test]` and a `/// Native-only: <reason>` doc line. A file under
   `crates/calc-func` or `crates/calc-value` that is not own work (third-party code or data, or
   unclear origin) gets an entry in `migration/licence-ledger.json` (`path`, `class`, `reason`);
   the ledger lists exceptions only, and an unlisted file counts as own work. What you may read or port when working out how Excel computes a
   function is in `docs/plan/RESEARCH_SOURCES.md`: four source tiers, and an analyst/implementer
   split for sources whose code we may not use.

   `cargo xtask sweep` runs the slow and structural validation: the four architecture checks
   (dependencies, os-imports, wasm-refusal, and views: every `dna-view-*` crate has its layering rule and Classic stays one declaration), the licence ledger (every path it lists is a tracked file), the dependency ceiling (dna-onecalc and
   dna-formula-ui never reach calc-engine or calc-host, and may use calc-doc; dna-onecalc-desktop
   reaches no calc-host and no calc-engine; dna-calc does not depend on dna-onecalc, nor dna-calc-desktop), the portable packages' tests in headless Chrome and Firefox (a test that is
   neither run there nor marked `Native-only:` fails it), and xtask's acceptance suite. It takes
   hours and is never required for a commit: run it at a milestone or on a schedule, on a clean
   tree. Its release step runs workspace release tests once, then compares debug/release oracle corpus and full function-bank counts. `--skip <step>` leaves a step out.
4. **Measure.** Run the corpus comparison (`cargo xtask corpus`, or `cargo xtask compare` per
   workbook until it lands) before and after the package, and record the summary.
   Corpus comparisons use debug by default; `--release` selects the speed build in `target/release`.
   Dev builds optimise external dependencies and calc-verdict (corpus hashing); the calculation crates stay unoptimised.
5. **Close.**
   - The close note's numbers come from tool output you ran, not from memory or a plan.
   - Close with `br close <id> --reason "<what works now; evidence: tests, corpus summary,
     commits; still open>"`.
   - Gaps go into the next package's notes or into one root-cause bead per batch of corpus
     mismatches; never one bead per refusal.

`cargo xtask accept --id <id> --platform <p>` still runs a bead's registered acceptance cases and
writes a receipt under `target/accept/` and a copy under `target/accept-receipts/`; receipts are not committed. Use it where a package registers cases. It is not
required for every commit.

## How lanes build

- Tests by area, and a quick group of a few from each: `cargo xtask tests quick`, `cargo xtask tests area <area>`
  (docs/maintenance/TESTS.md). They are for reviews and merges; before a push it is `cargo xtask check`.
- While editing, use `cargo test -p <package>` with the name of a test. Before pushing, run `cargo xtask check` once. It
  looks at the changed files, chooses one of three levels (Govert, 2026-12-27) and prints which one and why:
  - **documents** (no source of a package changed, also Markdown and the tracker): nothing is compiled or tested. You
    may leave the command out.
  - **part** (most changes): compiles the changed packages and all packages built on them, and tests the changed ones.
    Tests that take more than 2 seconds (`tools/xtask/slow-tests.tsv`) run only when their module or name begins with
    the same word as a changed file or folder; the nightly build runs them all.
  - **full** (the engine core or the shared types): every test of the changed packages. For shared types also the tests
    of all packages built on them, without the slow ones.
- **The engine core** is `calc-func`, `calc-fml`, `calc-engine` and `calc-formula-kernel`. **The shared types** are
  `calc-value`, `calc-catalogue`, `calc-syntax`, `calc-doc-model`, `calc-session-types`, `calc-skin`,
  `calc-object-model`, `calc-macro-security` and `calc-verdict`, and with them the workspace's `Cargo.toml`, toolchain
  and outside packages in `Cargo.lock`. The lists are in `tools/xtask/src/light.rs`; change both together.
- **When only master moved** (a refused push, a pull), run the command again: it knows that your change passed, compiles
  it with what was merged and does not repeat its tests.
- To ask for more: `--full` runs every test of the changed packages, `--dependents` every test of all packages built on
  them too, `--all` everything, as the nightly build does. Add a slow test, or see the check grow slow:
  `cargo xtask check --times` (Linux) times the changed packages' tests and renews the list.
- The check also compiles touched portable packages for wasm32, and on Windows the touched packages for Linux if that
  target is installed. On a Linux machine with `libwebkit2gtk-4.1-dev` it also compiles DNA Calc's Linux window (the
  feature `window`) when one of its packages is checked, so each night too; without that package it says so. Each run
  prunes superseded artifacts older than two hours.

## Extend, never duplicate

Before you create a fixture, oracle workbook, generator, test helper, adapter, registry, tool
command or document, look for the one that already exists and extend it. There is:
- one catalogue oracle for calc-func, `crates/calc-func/tests/fixtures/catalogue` and its generator, to which
  each package adds its own section (its own `sheet-*.txt` or `prefix-*.txt` file, appended to
  the lists in `make-catalogue-fixtures.ps1`). Adding a row: edit your section file, regenerate
  (`make-catalogue-fixtures.ps1 -OutDir crates/calc-func/tests/fixtures`), commit. Nothing else
  is required to build, test or commit. The catalogue is captured per sheet
  (`crates/calc-func/tests/captures/catalogue/sections/`), each capture keyed by its sheet's content, so your
  change leaves every other sheet's capture valid; your sheet is "awaiting capture" (counted apart
  in `cargo xtask corpus`, never a pass, failing no test) until someone runs `cargo xtask capture
  --pending`, which captures every pending sheet of every oracle, one Excel session per sheet,
  and writes the section captures (commit them). The same holds for every other oracle workbook
  and its `oracle.capture.json`. The Excel build, worker version and saved package a capture
  records are provenance, never a condition of whether the capture is valid. The build does say which version of
  Excel an answer belongs to: where a version changed an answer, the function follows the version the calculation names
  and both answers are kept (docs/design/excel-versions.md);
- new numeric research questions go in a separate new workbook, written by the same generator
  and read by the same capture route. Never add them to a captured workbook: CELL, SHEETS and
  INFO can depend on its sheet positions or full sheet list. Preserve existing capture keys;
- one corpus harness (`cargo xtask corpus`);
- one adapter from OxFunc's types (`catalogue/kit.rs`);
- one verdict path;
- one program that takes a function from questions to a landed repair, `cargo xtask cells work` (dc-zqans): it is
  changed only by commit with its tests passing, never while it runs.
- one list of every case where we and Excel differ, `crates/calc-func/differences.tsv`, each with a cause and a decision; how
  results are tested again, repaired, explained and published: docs/maintenance/RESULTS.md;
- one policy for where we are not as Excel, one card for it in the UI, and one dialog with all its settings: docs/design/COMPATIBILITY.md;
- one list of the worksheet functions whose code has been reviewed, `crates/calc-func/function-sweep.tsv` (dc-mdn6p); only
  `cargo xtask cells sweep` sets a tick in it.

A merge conflict in a shared file is cheaper than a second copy of it: pull often, keep your
additions in their own section, and resolve conflicts keeping both sides. If you believe a
second copy is really needed, say why in the commit message.

## Honesty rules

1. **Provenance before value.** Only a value the engine actually calculated counts as
   calculated. A file cache, a stale value or a typed not-modelled result never scores as a pass.
2. **Typed refusals, counted.** What is not implemented returns a typed not-modelled refusal
   naming the work package that owns it. A refused formula is a failure in every statistic
   (owner ruling, 2026-10-23): every report gives pass = matched Excel, and fail = mismatched +
   refused (+ failed or missing), as counts and a pass rate over all formula cells, never a
   rate over calculated cells only.
3. **No faked behaviour.** No hard-coded answers, no weakened assertions, no golden files
   regenerated to force green, no `todo!()` in commits.
4. **One of everything:** one evaluator, one graph, one capture lineage, one verdict path.
5. **Test the route the application runs**, not a parallel route built for the test.
6. **Measure, do not assert.** Claims never exceed the evidence. Reports say what the product can
   now do, then the evidence, then what is still open.

## Git: master only

- The loop is `git pull --no-rebase`, work, commit, `git push`.
- Never use branches, worktrees, rebase, force push or `reset --hard`. The one exception is the licence
  history cleanup (dc-96l.7): the orchestrator force-pushes once per repository, after a
  backup and with the lanes paused. No lane agent force-pushes.
- If a push is rejected, pull with `--no-rebase`, run `cargo xtask check` again (it does not repeat tests that passed) and push again.
- Never run two cargo invocations in one target directory at the same time.
- Everyday work builds debug; `cargo xtask bench` measures the `perf` profile (release optimisation with line tables).
- Before any performance change lands, including CPU features (`target-cpu`, FMA), SIMD or rewritten arithmetic, run `cargo xtask corpus --oracle --profile perf` and `cargo xtask witness judge --bank full --profile perf --report <json>`; their counts must match debug.
- Dev debug info is off; panic and assertion locations remain available. Set `CARGO_PROFILE_DEV_DEBUG=line-tables-only` locally for debugger or backtrace line numbers.
- Builds and tests share `target/debug`; only the lightweight xtask launcher uses `target/xtask`. The linked harness runs a temporary copy under `target/xtask/run` so Windows can rebuild its original.
- Never commit `target/`, Excel lock files, secrets or bulk corpus files.
- Commit messages end with the attribution line the harness asks for.
- Only `br` writes `.beads/`; never hand-edit `issues.jsonl`. Comment ids are numbered per clone (highest + 1), so two
  lanes that comment between pulls reuse an id and the next import renumbers one ("PRIMARY KEY constraint failed").
  Every tracker write: `git pull --no-rebase`, `br sync --import-only`, the `br` write, `br sync --flush-only`, then
  commit and push at once. On a conflicted merge of `issues.jsonl` take theirs, import, redo your `br` writes.
  On Windows set `RUST_MIN_STACK=67108864` for `br sync`; the default stack overflows.

## Writing

Write plainly about what the work does: say concretely what is done, what blocks what,
and what is left.

**Text for people who use DNA Calc** (pages, READMEs, release texts, messages in the program; owner, 2026-12-24). Assume a reader
who knows Excel and has never seen DNA Calc. Where a text first mentions something that Excel does not have, or that works
otherwise, say in full sentences what it is, what happens if the reader does nothing, and how to change that, and link to its page
in `docs/user`. Keep separate things in separate sentences: macros and add-ins are two. `docs/user/README.md` lists these features with
the one name each has; a new one gets its paragraph there first. A fact that the program knows, such as what a level allows or
which add-ins load, stands in a table that a test compares with the code. Every last-bit difference matters
(owner, 2026-12-25): never tell a reader to ignore one, or that few people need to care. Use the term ULP, and explain it where a text
first uses it.

## Red master

- **The nightly build** (`cargo xtask nightly`, tools/xtask/src/nightly.rs) runs at 22:00 on dna-koderbot in its own clone, `~/nightly-build/DnaCalc`. It builds all of master, runs every test and compiles every portable package for wasm32, so it catches what the check before a push leaves out. When something small broke, one Claude run repairs it, everything is checked again, and the repair is pushed only if that passes. After a pass it publishes dnacalc.com from that commit (owner, 2026-12-22). Last it tests CalcVBA's master in `~/nightly-build/CalcVBA`, natively and as WebAssembly in Node; that result has its own column and holds nothing back. So has the last step, `cargo xtask libraries`, which makes the packages of the three C libraries and runs their samples. After a green night it also compares master with every kept Excel answer and pushes the lists of what differs. How many places break the architecture rules has a column too, and holds nothing back either. One line a night goes to `~/nightly-build/nights.tsv`, which the project's Control Room page shows, and the output to `~/nightly-build/logs/`.
- When the line is red, the morning loose-ends run (`tools/housekeeping/housekeeping.py`) files one `master-red` P0 bead naming the last green commit, with a line `failing: linux <package> <target> <test>` for each failing test (the known-red rule below reads those lines), or updates the open one; when it is green again, it closes the bead.
- The Handbook (handbook.dnacalc.com) and the function fuzzer on dna-firehorse (`cargo xtask fuzz smart`) run on the newest commit whose nightly line is green, not on master (owner, 2026-12-21). The morning loose-ends run moves them; `refresh-binary.sh` takes that commit as its argument.
- Windows and the Mac are tested each night by the workflow `every-system` on GitHub's machines (docs/maintenance/EVERY_SYSTEM.md). The browsers' full tests have no scheduled check: run `cargo xtask sweep` on Windows at a milestone, between 01:00 and 07:00. `cargo xtask health` is run by hand with it; a count that grew goes into one P2 bead 'Code health drift', never a P0.
- Keep pushing after the light check; an exact test named for this platform in an open `master-red` bead is printed as failed, known red. Full checks never excuse it.
- A fault the night finds is repaired the same day (Govert, 2026-12-27): fix forward, with the causing lane or a repair lane citing the bead.
- Revert only for a major blunder: a platform cannot compile and has no fix within 30 minutes; secrets, unlicensed source or bulk corpus committed; corrupted evidence; or four hours red with no repair under way.

## Platforms

- **Per push:** `cargo xtask check` on the machine you work on, Windows or Linux. Windows-only
  behaviour (Excel, COM, x87 on this CPU) is exercised by the Windows sessions and the sweep.
- Tests with platform-dependent behaviour assert both branches with `#[cfg(windows)]` and
  `#[cfg(not(windows))]`; an unavailable capability needs an asserted refusal.
- **Numbers on every machine:** the workflow `mac-numerics` compares the bits on M and Intel Macs, Linux and Windows, x86-64
  and ARM, on GitHub's machines ([tools/mac-numerics](tools/mac-numerics/README.md)). Run it by hand after a change to
  arithmetic, or to a value that a machine or its libraries can enter.
- **Per milestone:** `cargo xtask sweep` on Windows (it includes wasm in headless Chrome and
  Firefox), and the tests on Linux (a WSL clone of the pushed commit; WSL is offline and builds
  from `~/cargo-vendor`).
- **GitHub's hosted machines** (owner, 2026-12-28: "Please make maximal use of this facility to do the testing on Windows,
  Linux and on Mac"): `every-system` (every night), `program`, `mac-numerics` and `dotnet-for-add-ins` run DNA Calc
  on real Windows, Linux and Mac machines.
  This replaces the ruling of 2026-10-20 that GitHub's machines stay unused. Read `docs/maintenance/EVERY_SYSTEM.md` first: runs are public,
  use no secrets and only the free standard machines, and never start on a push or a pull request. The old `ci` workflow
  stays disabled: do not enable or dispatch it.
- **Excel on this machine** (owner ruling, 2026-10-21): any agent may use Excel here. That
  includes opening any workbook, macros, add-ins, COM automation, `cargo xtask capture`, and
  several Excel processes at once. Stop only the Excel processes your own scripts started; the
  owner's own Excel stays. Never change a Trust Center, macro-security or registry setting.
  Excel lock files are never committed, and a workbook from outside the repository keeps its
  provenance and licence record before its capture is committed.

## R2 storage (large evidence)

- Two private buckets on Cloudflare account `5514060cba509f0d9a72a45cdfb8ff1e` (endpoint
  `https://5514060cba509f0d9a72a45cdfb8ff1e.r2.cloudflarestorage.com`): `dnacalc-corpus`
  (`windows/corpus/`, `runs/<host>/<YYYYMMDD>-<label>/`) and `dnacalc-evidence`
  (`research/round<NN>/`, `excel/<capture-set>/`, `_setup/` for verification only).
- Use `rclone --config <file>` with remote `r2`: Windows `%APPDATA%\dnacalc\rclone.conf`, Linux
  `~/.config/dnacalc/rclone.conf`.
- Copy only, to a new dated prefix, with `--checksum`; afterwards `rclone check --one-way` and record
  the prefix with its file and byte counts. Never `sync`, `move`, `delete` or `purge` on R2.
- Never read, print, log or pass the keys (no `cat` of the config, no `rclone config show`, no keys
  on a command line or in the environment). If a key is shown to you, stop and tell the owner.
- Large raw run outputs go to R2 and are cited by prefix and counts in reports, not committed.
