# Answers to p2-16-tooling-deps-pins

The review's report: [p2-16-tooling-deps-pins.md](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md). The numbers count its findings from the top.

## 16-01 Use-After-Free on `TKIND_ALIAS` to Pointer, `SAFEARRAY`, or `CARRAY`

Review: high, [line 17](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L17). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

What an alias names is read before its description is given back. This tool runs on Windows only; it is compiled here, not run.

## 16-02 Stacked/Tree Borrows Flexible-Array UB, Unchecked Null Dereferences & Unbounded Recursion

Review: high, [line 22](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L22). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The bounds are read through the pointer that Windows gave, null pointers are checked, and types are followed to a fixed depth.

## 16-03 Hardcoded Owner Excel PID `3144` and `None != None` Receipt Hash Bypass

Review: high, [line 30](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L30). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A receipt without a hash is refused, and so is one whose hash differs. The number of one old process is gone from the Rust code. The scripts on the PC keep it in their own check.

## 16-04 Reader-Thread Integer Overflow Panic + Mutex Poisoning Double-Panic Abort in `Client::drop`

Review: high, [line 45](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L45). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A lock that a panic left is taken over, and an answer whose place or size does not fit ends the connection with an error.

## 16-05 Unbounded ReDoS (Exponential Backtracking) via `regress 0.12.0` Bypassing CalcVBA Execution Budgets

Review: high, [line 54](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L54). **True; left as it is, with the reason.**

As 13-05: VBScript's own engine goes back in the same way and can take as long. A macro that does this holds only itself, and the person can end it with the program.

## 16-06 Unbounded WebSocket Frame/Message Allocation & Unauthenticated 256 MiB Thread-Per-Connection DoS

Review: high, [line 60](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L60). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A message may be as long as the largest workbook that opens, plus what base64 adds. The number of connections and their stacks: see 07-03.

## 16-07 Unchecked `VerQueryValueW` Length/Alignment and Signed `FUNCDESC::oVft` Sign-Extension

Review: medium, [line 69](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L69). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The length and place of the version are checked, and the offset is read as a number without a sign.

## 16-08 Silent Fabrication of `0.0` / `false` / `""` Oracle Observations on Corrupt Wire Fields

Review: medium, [line 76](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L76). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A field that can't be read makes the answer an error. It never becomes 0, false or an empty text.

## 16-09 Unchecked `Arg` Dimension Panic, Abandoned Non-Sweep Slot Leak & Unbounded Handshake Loop

Review: medium, [line 85](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L85). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The shape of an argument must fit its values, a request that ran out of time gives its place back, and the handshake has a time limit.

## 16-10 Unchecked ICU `UErrorCode` & Preflight-Length Slice Panic

Review: medium, [line 94](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L94). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The status and the length are checked before the text is taken.

## 16-11 Over-Privileged `OpenProcess(PROCESS_TERMINATE)` Before Image Check & Unbounded Pipe/Thread Leaks

Review: medium, [line 99](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L99). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Output and threads have limits. The right to end the process is still asked for together with the others: the program is started by this tool itself, and its name is checked before it is ended.

## 16-12 Cross-Repo Pin Drift, Unverified `library.image` Bytecode ABI Coupling & Gitignored `CalcVBA/Cargo.lock`

Review: medium, [line 106](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L106). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The pins now name one commit of CalcVBA everywhere, in CalcForms too, and `cargo xtask check` fails when the lock file has two. It is a check of the commit and so of the compiled images (see D-04). CalcVBA's lock file stays out of its repository, because it is a library.

Test: `one_repository_of_ours_from_two_commits_is_found`.

## 16-13 Unprotected `serde_json` `arbitrary_precision` Feature-Unification Hazard

Review: medium, [line 114](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L114). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

See 02-13.

## 16-14 Unmaintained `sxd-document 0.3.2` / `sxd-xpath 0.4.2` Exposed to Untrusted Workbook XML & XPath

Review: medium, [line 119](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L119). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

What goes to these two libraries is held to a depth first, in `FILTERXML` (see 01-04) and in the custom XML parts (see A-02). Another XPath library that is maintained and works in the browser does not exist for Rust yet.

## 16-15 Accidental Dual-JS-Engine Feature Unification (`rquickjs` + `boa_engine`) in All Desktop Apps & Dead `rkyv 0.8.18` Dependency Footprint

Review: medium, [line 127](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L127). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The dependency on `rkyv` is gone. Boa stays: `calc-addin-host` compares the two engines in its tests, and the products start QuickJS only.

## 16-16 Ancient `memmap2 0.2.3`, Legacy `dwrote 0.11.5`/`winapi 0.3.9` & Platform Binding Fragmentation

Review: low, [line 134](../2026-12-25-baseline-review/pass2/p2-16-tooling-deps-pins.md#L134). **True; left as it is, with the reason.**

All of these come with other packages (Cranelift, font-kit, wry). They go when those packages change, and that is a normal upgrade with its own tests.
