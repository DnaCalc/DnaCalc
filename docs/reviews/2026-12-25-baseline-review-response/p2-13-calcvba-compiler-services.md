# Answers to p2-13-calcvba-compiler-services

The review's report: [p2-13-calcvba-compiler-services.md](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md). The numbers count its findings from the top.

## 13-01 Shared `/tmp/calcvba-debug/<pid>.json` Rendezvous File Race Exposes Debug Bearer Token

Review: critical, [line 19](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L19). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

See 06-05: the folder is the user's own and closed to others, and the file is made new.

Test: `a_rendezvous_folder_that_others_can_open_is_refused`.

## 13-02 Unix Domain Socket `bind` + `chmod 0o600` TOCTOU and Missing Peer UID Verification in `calcvba-service`

Review: high, [line 42](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L42). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The socket is made in a folder that only the user can open, and a peer must have the user's number.

## 13-03 Unbounded Line Reads, Unbounded Inbound Channel, and Unbounded Thread-Per-Connection Spawning in `calcvba-service`

Review: high, [line 61](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L61). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Lines, waiting messages and connections all have a limit.

## 13-04 Unbounded Recursion in `calcvba-syntax` Parser, `GreenNode::drop`, and `calcvba-bind` Causes Stack Overflow on Untrusted VBA

Review: high, [line 81](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L81). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Expressions and blocks may nest to a depth that all later steps can walk. A source past it gets one error and is not read further.

Test: `a_source_nested_without_end_is_refused_and_a_deep_one_runs`.

## 13-05 Catastrophic Backtracking (ReDoS) and Unbounded Replacement Expansion in `calcvba-lib/src/regexp.rs`

Review: high, [line 103](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L103). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A replaced text can't outgrow what a VBA string holds; then the macro gets error 7. A pattern that takes for ever holds only the macro that uses it, as in VBScript's own engine, and the library has no way to stop it half way.

## 13-06 Native AOT Admission Gaps Cause Compiler Panics and O(N) Static Data Blowup

Review: medium, [line 120](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L120). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

All five shapes are refused before they are lowered.

## 13-07 `CalcImage::verify()` / `verify_program()` Structural Verification Gaps on Untrusted `.oxi` Images

Review: medium, [line 143](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L143). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The check now also covers what instructions name: record layouts, fields, external calls and their parameters.

## 13-08 Quadratic `O(N^2)` CPU DoS, Unbounded Header Count, and Silent Length Clamping in `calcvba-dap` Framing

Review: medium, [line 163](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L163). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

At most 64 header lines are read. The body is parsed again only when a `}` came, because nothing else can complete it. A length past the limit is an error.

Test: `headers_without_end_and_a_body_past_the_limit_are_refused`.

## 13-09 Single-Threaded Blocking Handshake DoS in `calcvba-debug-agent` & Orphaned Child Process on Unauthorized Connection in `calcvba-dap::launch`

Review: medium, [line 179](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L179). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

- A peer that hangs up or says nothing no longer ends the listener, and closing the port ends a handshake under way at once.
- The adapter takes only the connection that has the token, and it ends the program that it started if none comes.
- One handshake at a time stays: a peer that says nothing is dropped after 10 seconds.

## 13-10 `defer.rs` vs `lowering.rs` Minor Edge-Case Admission & Truncation Gaps

Review: low, [line 195](../2026-12-25-baseline-review/pass2/p2-13-calcvba-compiler-services.md#L195). **True; left as it is, with the reason.**

This part only decides when code is compiled. If it is wrong about a procedure, that procedure is compiled or refused a little later, with the same result.
