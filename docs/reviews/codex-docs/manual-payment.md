# The library walkthrough can return the old loan payment after a rate change

**High — a script can report a stale payment as current.** Python 3.14.4 and Node 25.8.1 on Linux x64, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide commit `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. In an empty directory install the wheel or npm archive as in the Python or JavaScript guide.
2. Copy [manual.xlsx](cases/manual.xlsx) and [auto.xlsx](cases/auto.xlsx) there. They contain the guide’s 250,000 loan over 240 months, with a correct saved payment for 9.25%. Only the calculation mode differs.
3. Run [manual-read.py](cases/manual-read.py) with `python3 manual-read.py` or [manual-read.mjs](cases/manual-read.mjs) with `node manual-read.mjs`. Each opens one file per engine, sets B3 to 0.115 and reads B4, following the [website’s workbook example](https://dnacalc.com/libraries/).
4. Compare the immediate read with the last line for each file, after the script calls `book.calculate()`.

| Mode | Before | After setting 11.5% | After explicit calculation |
|---|---:|---:|---:|
| Automatic | 2289.67 | 2666.07 | 2666.07 |
| Manual | 2289.67 | **2289.67** | 2666.07 |

**Observed** — B3 reads back as 0.115 in both. The manual workbook returns a normal number for B4 with no warning. The old payment understates the new one by 376.40 per month.

**Expected** — The common guide `docs/guide/libraries/README.md` says “reading one calculates what it needs”. Readers applying that rule to an existing workbook expect 2666.07. Respecting manual mode is reasonable, but the guide needs to explain that the read can return a previous result and that an explicit calculation after editing is necessary when the file may be manual.

**Reproduction** — 2/2 independent workbook pairs in Python and Node, with a further successful replay of the attached files in each language. C# also gave the stale payment until Calculate() in 2/2 fresh processes.

**C# cross-check** — In a .NET 10 console project with the released DnaCalc package, use [Program.cs](cases/Program.cs) and put [the four input workbooks](cases/) auto.xlsx, manual.xlsx, standard.xlsx and epoch.xlsx in the working directory. Run `dotnet run`. The program checks the payment, dates and random draws in that order.

**The explanation can disagree with the payment.** In two more fresh folders with the same wheel and manual.xlsx, run [manual-steps.py](cases/manual-steps.py) with `python3 manual-steps.py`. After the rate change the guide's “How a value came about” loop ends at 2666.0741, while reading B4 immediately before and after the loop gives 2289.67. Saving this file changes the read to 2666.07, also seen after reopening. A script can quote one payment and send a workbook showing another. Call `book.calculate()` before reading or explaining the result.

## The benchmark can accept two stale payments as equal

Linux x64, driver and `tools/model-drive/README.md` at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, with the same release's C library.

1. Build with `cargo build -p model-drive --locked`, put the debug executable on PATH and set `lib` to the absolute path of lib/libdnacalc.so. In an empty directory use [auto.xlsx](cases/auto.xlsx), [low](cases/drive-rate/low.drive.json) and [high](cases/drive-rate/high.drive.json). Both cases switch to manual calculation in setup, write the rate twice and read B4 after each write. Only the rates differ.
2. Run `model-drive run high.drive.json --route model --out model-high --library "$lib" --threads 1`. Repeat with low.drive.json into model-low. Run `model-drive compare model-low model-high`. Check the after lines in both loan.answers.tsv files.
3. Repeat both runs with `--route lib` and fresh output folders. Then try both routes with the [low](cases/drive-rate/low-calc.drive.json) and [high](cases/drive-rate/high-calc.drive.json) controls, which insert a calculate step between each write and read.

**Observed** — The model route accepts both runs. Compare exits 0 with “all 4 the same”. The final bits in both files are `40a1e3558c1cfb43` (2,289.67 rounded). The lib route exits 1 on both runs with “a cell that was read is out of date”. With calculation both routes succeed, agree on the higher payment of 2,666.07 and distinguish the two rates.

**Expected** — The manual switch explains the old payment. The guide should warn that only one of these routes stops on the stale read. A successful comparison on the model route can compare two old answers. Include calculate before reading payments in a manual case.

**Reproduction** — 2/2 fresh folders with eight independent driver runs per folder. All output directories started empty.
