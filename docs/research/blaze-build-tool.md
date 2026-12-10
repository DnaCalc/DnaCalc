# Should we build with blaze? (dc-knkln, stage 1)

Lane blz1, 2026-12-10, on dna-firehorse (Linux x86_64, 16 cores, 62 GB RAM, shared with two or three
building lanes).
- **Method:** reading, plus measuring our own cargo builds. Blaze was not installed, built or run, and
  its install script was read as text only.
- **Source read at:** 55c4c7cdc.
- **Marking:** "vendor claim" marks what Indexable says and we did not check.

## Recommendation: no, not even for the Linux inner loop

1. **It cannot build calc-func on our machines.** On x86_64, calc-func's Excel-exact numerics run x87
   instructions in `asm!`: 19 blocks in `crates/calc-func/src/ported/excel_numeric/x87.rs`, using `fld`,
   `fstp`, `fpatan`, `fyl2x`, `f2xm1`, `fsin`, `fprem1`, `fscale` and more.
   - Blaze's x86-64 assembler takes only `fldcw` and `fnstcw` from the x87 set: "Anything else is
     refused by name, never guessed" (`crates/blaze-emit/src/opt/x86_64/asm/assemble.rs`).
   - Its stable and canary releases are aarch64 only. The last x86_64 Linux build is v0.20261122.0, and
     its docs say "Linux x86-64 has a release build, and CI runs no test on it".
   - It has never shipped Windows and does not emit wasm32.
2. **Our edit loop leaves little to win.** A one-edit `cargo check` takes 2 to 5 s and a one-edit test
   build 9 to 13 s. The per-commit check takes 65 to 74 s, of which about 43 s is tests running.
3. **The price is high.** It is a seven-week-old compiler, unsigned, with 96% of commits from one
   person. It would run on hosts that hold agent sign-ins and git keys. It has its own type and borrow
   checker, and its security page warns that "a program rustc rejects may build".

**What would change it.** The answer moves to "Linux inner loop only" when all of these hold:
- signed x86_64 Linux releases that its CI tests, on a steadier line than daily canaries;
- an x86-64 assembler that takes the x87 instructions above;
- a stage-2 trial with test results equal to rustc's and bit-identical corpus and witness counts.

A one-edit test build past about a minute would also strengthen the case. Releases, evidence, captures
and the per-push check stay on rustc whatever happens. Re-read it in about three months.

## What it is

- **A replacement for the whole toolchain** (source, [paper](https://ix.dev/blaze/paper.pdf)): "zero
  rustc invocations".
  - Front end: its own, with the parser from rust-analyzer, and name resolution, type check, borrow check
    and a trait solver "ported rule by rule" from rustc's next solver.
  - Back end: its own non-LLVM code generator, most mature on AArch64; its own linker; its own driver that
    reads Cargo workspaces.
  - `test` and `run` execute through a lazy JIT. It compiles the real std of nightly-2026-10-27 plus about
    5,900 added lines, and it ignores `rust-toolchain.toml` (we pin 1.94.1).
- **Speed (vendor claim):** 19 to 83 times faster one-function rebuilds on six projects, on 16-core Linux
  AArch64, "both warm, same linker, median of 5 edits".
  - The cargo profile, and whether `check` or `build`, are not stated; the harness is not in the
    repository.
  - Its own older x86-64 table (`docs/results.md` §11) gives 3.7 to 26 times on edits, and 0.5 times on
    cold builds, which is slower.
  - A user measured a library edit at 6.7 s against cargo's 0.97 s on an older canary
    ([#1919](https://github.com/indexable-inc/blaze/issues/1919)).
- **Maturity.**
  - Created 2026-10-19; 10,427 commits, 96% from the founder's two addresses and 2,392 with AI co-author
    trailers.
  - Only dated canary tags. The paper says x86-64 and Windows "lag", with cold std coverage of 86.8%.
  - About three people ([tracker](https://yctierlist.com/s26/indexable/)).

## Dangers for us

- **a. Numbers.**
  - What is safe, checked in code: FMA contraction and reassociation happen only under fast-math or
    opt-in flags. Float formatting is std's `flt2dec`/`dec2flt`, unchanged. `sin`, `exp` and `ln` call the
    platform libm, as std does.
  - What is not: on x86_64 our x87 route does not compile. On AArch64 calc-func would take the software
    x87 path, not the route our Windows evidence runs. serde and thiserror derives are replaced by
    blaze's own versions by default. A shipped macOS build used CPU features the host lacked
    ([#3167](https://github.com/indexable-inc/blaze/issues/3167), open).
  - So a lane could see a pass or witness count that rustc would not give, and nothing that counts may
    go through it.
- **b. Targets.**
  - Windows: our binaries are `x86_64-pc-windows-msvc`, cross-built with cargo-xwin (the bead says
    `-gnu`). Blaze has no Windows release, and its proc-macro worker refuses non-Unix hosts.
  - wasm32 with wasm-bindgen and Leptos: not emitted.
  - C code: `cc` build scripts (calc-xll-shim) use a clang 23.1.4 that blaze downloads itself.
- **c. Supply chain.**
  - Installer: `curl | sh`, with SHA-256 sums from the same host, no signatures. The current stable assets
    were uploaded from a personal account, and each release is built by the previous blaze binary.
  - SECURITY.md: "a prototype and has not had a security review"; the sandbox "has not been reviewed as a
    security boundary"; plain `blaze test` runs build scripts and proc macros "outside any sandbox".
  - Network: a LAN peer probe is on by default during crate fetch. It sends UDP multicast to
    239.255.77.77, broadcasts on port 41729, and carries crate hashes, which tells the local network which
    crates we build. We found no telemetry endpoint.
  - Its Claude plugin says it "tells Claude to run blaze's instead" of cargo, and that `blaze agents install
    claude` "writes the same hooks into `.claude/settings.json` … `--strict` makes the `Bash` hook refuse
    cargo and rustc" (`plugins/claude/README.md`; the subcommand is missing from the current CLI). We did
    not act on it, and no text addressed an outside agent.
- **d. One build store for many lanes.**
  - `~/.blaze/store` has lock-free readers, a locked commit and a 12 GiB budget.
  - Corruption and stale-answer bugs have been fixed
    ([#3074](https://github.com/indexable-inc/blaze/issues/3074) to #3076). Others are open: a stale
    build-script module ([#3399](https://github.com/indexable-inc/blaze/issues/3399)), failures replayed
    from the cache ([#3401](https://github.com/indexable-inc/blaze/issues/3401)), and broken state after an
    OOM kill ([#3410](https://github.com/indexable-inc/blaze/issues/3410)).
  - Memory reports run from 7.5 to 20 GB per process
    ([#261](https://github.com/indexable-inc/blaze/issues/261), #1919), against 62 GB here for three or
    four lanes. It needs io_uring ([#3360](https://github.com/indexable-inc/blaze/issues/3360)).
- **e. Two compilers.**
  - Code that passes blaze and fails rustc turns master red.
  - False greens:
    - a crate that does not compile reported as built
      ([#780](https://github.com/indexable-inc/blaze/issues/780), closed "not planned");
    - doctests skipped ([#2917](https://github.com/indexable-inc/blaze/issues/2917), fixed);
    - a failed macro reported as a passing test
      ([#3347](https://github.com/indexable-inc/blaze/issues/3347), open);
    - errors behind non-default features missed
      ([#3348](https://github.com/indexable-inc/blaze/issues/3348), open).
  - If the company stops, the code is Apache-2.0, but rebuilding it needs a previous blaze binary.

## Our numbers (cargo 1.94.1, host sccache, `CARGO_BUILD_JOBS=8`)

- **Method:** median of three runs; one run when a run takes over two minutes. Load is the 1-minute
  average on 16 cores.
- **Edits:** each one-edit run adds a real statement to a function body, changed between runs and undone
  afterwards.
- **Raw rows:** `~/codex-runs/blz1/measure.tsv` on dna-firehorse.

| What | Median | Runs | Load |
|---|---|---|---|
| calc-func one-edit `cargo check -p` | **4.8 s** | 6.6, 4.8, 4.5 | 16-17 |
| calc-func one-edit `cargo test -p --no-run` | **12.7 s** | 17.9, 12.7, 11.9 | 18-20 |
| calc-engine one-edit `cargo check -p` | **2.2 s** | 2.5, 2.2, 2.1 | 16 |
| calc-engine one-edit `cargo test -p --no-run` | **8.8 s** | 8.8, 9.2, 8.4 | 17-19 |
| calc-func `cargo check -p`, empty target | 32.6 s | one run (indicative; repeats blocked by disk) | 13-16 |
| calc-func `cargo test -p --no-run`, empty target | 64.8 s | one run (indicative; repeats blocked by disk) | 9-11 |
| the same without sccache | 70.4 s | one run | 9-11 |
| per-commit `cargo xtask check`, one-line calc-func change | **65-74 s** | 74.5, 65.3 (third run blocked by disk; first run in a fresh target: 134 s) | 13-17 |
| OneCalc browser bundle, empty target | 19.8 min | one (4.0 min harness, 15.7 min wasm) | 13-23 |
| OneCalc browser bundle after a one-line calc-func change | **15.8 min** | one | 9-23 |
| CalcVBA (CalcVBA-cl3) | not measured | from 23:24 the disk stayed under the 15 GB start rule (13 GB, then 9.6 GB) | |

- **Noise.** Other lanes kept the load between 9 and 27, so first runs can be 40% slow. Read
  differences under about 20% as noise. Too noisy to use: the single cold runs and the sccache on/off
  pair (64.8 against 70.4 s), and the one-edit totals per linker (GNU ld 15.3 to 20.6 s). The link-step
  times themselves are steady.
- **Where the time goes.**
  - A one-edit calc-func test build (`--timings`, 14.6 s): the lib test harness (9.4 s) and the lib
    (7.1 s) rebuild in parallel, then the integration-test binary takes 7.0 s, of which linking is 0.5 s.
  - A per-commit check: `check --all-targets` 8 to 9 s, then `cargo test` 52 to 60 s, of which about 43 s
    is running 1,720 tests (27.4 s and 15.3 s, one binary after the other), then wasm32 check 4 to 5 s.
- **Linkers.** The link step alone for that test binary, with the one-edit total in brackets: rust-lld
  (default since Rust 1.90) 0.53 s (13.7 s), Ubuntu LLD 0.75 s (14.0 s), GNU ld 3.7 s (20.6 s).
- **Disk.**
  - Here: target folders of 12.1, 10.3, 2.0 and 2.0 GB in four DnaCalc clones, plus 13 GB of sccache.
    The bead gives 15 to 28 GB per clone on Windows (not measured).
  - In a long-lived clone, `deps/` holds 45 linked executables (5.5 GB), 730 rlibs (3.7 GB) and rmeta
    (1.2 GB). So the disk goes to statically linked test binaries and superseded artifacts. In a fresh
    target, 3.1 of 4.4 GB was incremental state. This is the pain blaze's design aims at: one 12 GiB store
    for all checkouts, and tests run without linked executables (vendor claim).
- **A target folder shared by two clone paths** (two copies of a one-crate workspace): cargo gives both
  the same artifact slot and judges freshness by file time. A clone whose source said `x * 3`, with an
  older time, ran the other clone's `x * 2` build.

## What we could do tomorrow without blaze

Measured means above; estimated means read, not run.

1. **Keep what is in place (measured).**
   - rust-lld links in 0.5 s.
   - sccache (host config since 2026-11-20; 38% hit rate) shares dependency builds across clones. On
     calc-func it made no difference beyond noise (64.8 against 70.4 s), because it cannot cache
     incremental workspace crates or linked binaries. It should save more on heavy dependency trees
     (estimated).
2. **A development bundle profile, likely the biggest win (estimated; its proxy measurement was blocked
   by disk).** A one-line change costs 15.8 min before a smoke test, because `web` is opt-level 3 with LTO
   in one codegen unit. A `web-dev` profile without LTO, incremental, would serve UI iteration.
   Acceptance, releases and evidence keep `web`.
3. **cargo-nextest (estimated; needs installing).** It would run the two test binaries in one pool and
   save at best about 15 s of a 65 to 74 s check. It costs a rewrite of xtask's libtest-JSON parsing and
   known-red matching, plus a separate `cargo test --doc`.
4. **Disk (estimated).**
   - Prune idle clones' incremental state and superseded test executables; xtask already prunes
     executables older than two hours.
   - Keep one integration-test binary per crate, as calc-func does.
   - Never share a target folder between clones.
5. **Not now.**
   - mold: under 0.5 s per link to win.
   - Cranelift: nightly only, changes code generation, 5 to 12% published.
   - The parallel front end: nightly only, 3 to 5% on incremental builds.
   - Dependencies at opt-level 0: measured 57.5 against 70.4 s cold; it slows tests and changes their code.
   - Toolchain 1.100: newer Cargo locking; it changes code generation, so it needs the corpus and witness
     comparison first.

## Sources

- **Blaze:**
  - [site](https://ix.dev/blaze/), [paper](https://ix.dev/blaze/paper.pdf),
    [repository](https://github.com/indexable-inc/blaze) (files cited by path),
    [releases](https://github.com/indexable-inc/blaze/releases), [install script](https://ix.dev/blaze)
    (read as text), the issues linked above, and a
    [Hacker News thread](https://news.ycombinator.com/item?id=50254300).
  - A `git log -S` search over the blobless clone fetched missing objects from the public repository. That
    was a read; nothing about us was sent.
- **Rust:** [rust-lld default](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable),
  [sccache and Rust](https://github.com/mozilla/sccache/blob/main/docs/Rust.md),
  [Cranelift 2026](https://goals.rust-lang.org/2026/improve-cg_clif-performance.html),
  [parallel front end](https://blog.rust-lang.org/2026/11/16/enabling-parallel-frontend-on-nightly/),
  [nextest](https://nexte.st/docs/benchmarks/),
  [shared target dirs](https://github.com/rust-lang/cargo/issues/12516),
  [cross-workspace cache](https://goals.rust-lang.org/2026/cargo-cross-workspace-cache.html),
  [lld, mold and wild](https://maskray.me/blog/2026-04-12-recent-lld-elf-performance-improvements).
