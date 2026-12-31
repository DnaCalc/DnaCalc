# Two loan runs pass comparison even though the first payment differs by 293.49

**High for anyone relying on the comparison to check a model.** Linux x64, `tools/model-drive` and its README at `0534775bedf796b5afb47e639b531693aaef93b3`, C library from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Build with `cargo build --locked -p model-drive`. Put the debug executable on PATH and set `lib` to the absolute path of the unpacked release's lib/libdnacalc.so.
2. In an empty directory place [loan-s.xlsx](cases/drive/loan-s.xlsx), [start5.drive.json](cases/drive/start5.drive.json) and [start7.drive.json](cases/drive/start7.drive.json). In setup they write 5% or 7% to Loan!B2 and read the payment from Loan!B10. Then both run the same three rate changes and reads. The before and after snapshots include the loan heading.
3. Run `model-drive run start5.drive.json --route lib --out lib-start5 --library "$lib" --threads 1`. Repeat with start7.drive.json and lib-start7. Run `model-drive compare lib-start5 lib-start7` and check the exit status. Inspect payment.answers.tsv in both directories.
4. Repeat with [include5.drive.json](cases/drive/include5.drive.json) and [include7.drive.json](cases/drive/include7.drive.json), using fresh directories. The only change is to take the snapshots of B10 instead of the heading. Repeat both pairs with `--route model` and new output directories.

**Observed** — All runs succeed. The first comparison says “all 5 the same” and exits 0. The five lines cover two headings and three repetitions. There is no record of the payment read during setup. The controls exit 1 and identify the difference at `before Loan!B10`. The two values are 1,625.56 and 1,919.05 to the cent. The published Python library gives those same amounts immediately after each initial write.

**Expected** — The README promises that every answer is kept. It describes setup as steps run once. A reader who explicitly asks to read the starting payment expects a disagreement there to fail the comparison. In `tools/model-drive/src/run.rs`, setup executes the read but discards the returned cells. Changing the address of that read alone to Missing!B10 stopped both routes. Readers need to include starting amounts in the `whole` array and make sure later setup steps do not change them before the snapshot.

**Reproduction** — 2/2 independent folders per route, including both control pairs and the missing-sheet check. No output directory was reused. The [intermediate payment report](drive-answers.md) concerns a difference the comparison detects. This one passes entirely.
