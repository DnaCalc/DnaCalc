# Fresh workbooks silently repeat the same random sample without a seed

**High — separate simulation runs can count the same draws as independent samples.** Linux x64, Python 3.14.4 and Node 25.8.1, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. In an empty directory install the release wheel or npm tarball as in the corresponding library guide.
2. Copy [random-workbooks.py](cases/random-workbooks.py) or [random-workbooks.mjs](cases/random-workbooks.mjs) there. Run `python3 random-workbooks.py` or `node random-workbooks.mjs`. The first workbook uses a default Engine, with no seed. It asks for RAND(), RANDBETWEEN(1,1000000) and RANDARRAY(2).
3. Exit the process and repeat from a fresh directory. Compare the four cells and the direct call to the engine’s RAND function.

**Observed** — Every default workbook started with exactly these four numbers in both languages.

```text
0.031268067488993245
389877
0.45848280094576543
0.9461509058106922
```

Forcing recalculation in Python advanced to a new row of results, but that second draw also repeated across runs. Calling RAND directly on the same unseeded engine gave different results in each process. Explicit seeds 7 and 8 gave distinct, repeatable workbook results.

**Expected** — Under “The same answers every time”, `docs/guide/libraries/README.md` says that without a seed “RAND and its relatives give new numbers” between runs. Readers need to know that fresh workbooks replay the same sequence and that independent runs currently need distinct explicit seeds.

**Reproduction** — 6/6 fresh processes each for Python and Node, plus a second fresh workbook in each Python process. The C# check reproduced the same four draws in 2/2 fresh processes.

**C# cross-check** — In a .NET 10 console project with the released DnaCalc package, use [Program.cs](cases/Program.cs) and put [the four input workbooks](cases/) auto.xlsx, manual.xlsx, standard.xlsx and epoch.xlsx in the working directory. Run `dotnet run`. The program checks the payment, dates and random draws in that order.

## Recording seed zero fails to reproduce an invoice sample

**High for a repeatable audit.** Same library release, guides at `b0bf095da98eb7e12151ec911259a33ff1259d26`. The setting matters in the other direction when a script supplies zero explicitly. This appears to be a convention missing from the guide.

1. In a fresh folder install the published wheel or npm archive as above. Run [sample.py](cases/spot60/sample.py) with Python 3 or [sample.mjs](cases/spot60/sample.mjs) with Node. Each program chooses invoices numbered 1 to 1,000. It records the seed in column A and alternates a direct RANDBETWEEN call in B with the same standalone formula in C. Six rows give twelve picks. The worksheet stores the answers as numbers.
2. Repeat in a second fresh folder. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc text py-0.xlsx` in each folder, or use js-0.xlsx for Node. Compare the first two picks, then the entire lists. Repeat for seeds 1 and 7.
3. For C# put [Sample.cs](cases/spot60/Sample.cs) in Program.cs of a new .NET 10 console project with the local DnaCalc.Excel package and run `dotnet run`. Inspect cs-0.xlsx. For C unpack the released archive, set both paths as in c.md and put [sample.c](cases/spot60/sample.c) there. Run `cc sample.c $(pkg-config --cflags --libs dnacalc_functions) -o sample && ./sample`. C takes all twelve picks by direct calls.

| Recorded seed | First pair in [one Python run](cases/spot60/first.xlsx) | First pair in [the next](cases/spot60/second.xlsx) |
|---|---:|---:|
| 0 | **319, 894** | **351, 186** |
| 1 | 567, 746 | 567, 746 |
| [7](cases/spot60/seven.xlsx) | 390, 17 | 390, 17 |

**Observed** — With seed zero, the sixteen lists from four runs in each of four languages were all different. Both nonzero seeds reproduced all twelve picks across languages, including the C program. Repeating the direct calls alone in C also changed the zero-seed list.

**Expected** — The shared guide recommends a seed to repeat a run. The C header and JavaScript settings describe a fixed start. Explain that zero means no fixed start for direct calls and standalone formulas. Start numbered batches at 1 and record the order of calls. Alternating the function and formula consumes successive picks from the same sequence.

**Reproduction** — 4/4 fresh processes per language, including two runs of the linked C# file after adding a null check. Verified the 36 saved lists against the CLI listings. The figures above are examples. A new zero-seed list can start with any pair.
