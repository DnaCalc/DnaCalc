# A differing loan payment cannot be read from the benchmark results

**Confusion when investigating a comparison failure.** Linux x86-64, `tools/model-drive` at `588c3093` and libraries-v0.3.1 (`acc14436`).

1. Build with `cargo build -p model-drive --locked`. Put `target/debug` on PATH and set `lib` to the absolute path of the released `libdnacalc.so`.
2. In an empty folder place [loan-s.xlsx](cases/drive/loan-s.xlsx), [a.drive.json](cases/drive/a.drive.json) and [b.drive.json](cases/drive/b.drive.json). Both start and end at 5% over three repetitions. Only the middle rate differs, 6% versus 7%. Each reads just the payment in Loan!B10.
3. Run `model-drive run a.drive.json --route lib --out a --library "$lib" --repeat 3`. Repeat with `b.drive.json` and `--out b`.
4. Run `model-drive compare a b`. Look for the middle payment in each payment.answers.tsv.

**Observed** — The comparison correctly exits 1, but its only detail is `round 1 : 9883a84807784f2c and 55b57ffe20fddf30`. The intermediate rows have a blank cell name and one digest for the entire repetition. Those hex strings are not the bits of the payments. Only the before and after snapshots show individual cell values. Neither contains the middle payment.

**Expected** — The README says “every answer is kept to its last bit” and that compare names the first differing values. Readers need to know that the tool can identify a repetition without retaining even its single payment. To investigate, a reader must capture that state separately, for example by ending the run after two repetitions with B10 in the final snapshot.

**Reproduction** — 2/2 fresh pairs of folders and processes with identical diagnostics. The result format follows the digest used by `tools/model-drive/src/run.rs`. This is a documentation discrepancy, with no evidence of an incorrect payment calculation.
