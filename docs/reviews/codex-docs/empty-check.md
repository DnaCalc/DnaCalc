# A loan comparison reports three matches after reading no payments

**Misleading result when writing a benchmark case.** Linux x64, `tools/model-drive` at `0534775bedf796b5afb47e639b531693aaef93b3`, C library from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Build with `cargo build --locked -p model-drive`. Put the debug executable on PATH. Set `lib` to the absolute path of the release's lib/libdnacalc.so.
2. Put [loan-s.xlsx](cases/drive/loan-s.xlsx), [single5.drive.json](cases/drive/single5.drive.json) and [single7.drive.json](cases/drive/single7.drive.json) together in a fresh folder. The cases write three rates starting at 5% and 7%. For the one payment cell they use `"whole": "Loan!B10"`. There are no setup steps or intermediate reads.
3. Run `model-drive run single5.drive.json --route lib --out lib-single5 --library "$lib" --threads 1`. Repeat with single7.drive.json and lib-single7.
4. Run `model-drive compare lib-single5 lib-single7`. Check its status, the two payment.answers.tsv files and `cells_compared` in payment.times.json.
5. Repeat in new directories with [list5.drive.json](cases/drive/list5.drive.json) and [list7.drive.json](cases/drive/list7.drive.json). These put square brackets around the address, as in the README example. Repeat both comparisons on the model route.

**Observed** — With the single string, all commands exit 0. The comparison says “all 3 the same”. Both timing files record zero cells compared. The three lines per answer file contain only the same code for an empty set of readings. With brackets, the comparison exits 1 and names the differing final payments of 1,653.86 and 1,949.64.

**Expected** — The example shows the working syntax. A reader shortening a list to a single address can make a mistake that looks like a successful test. The README should spell out that whole must be an array even for one cell. An invalid field should be flagged. A run with no observations should not supply a count of matching answers. The case reader treats a string as an absent list, and the comparison counts one line per repetition even if it contains no readings.

**Reproduction** — 2/2 fresh pairs per route for each spelling, with new output directories throughout. The valid list control caught the difference every time.
