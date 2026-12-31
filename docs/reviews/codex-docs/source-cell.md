# The example for tracing a value points to the cell that gave the other answer

**High — wrong source shown for a calculated amount.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh directory install the release package following `docs/guide/libraries/python.md`, `javascript.md` or `csharp.md`. For C# start with an empty .NET 10 console project and the two release packages available locally.
2. Use [source-cell.py](cases/source-cell.py) with `python3 source-cell.py`, [source-cell.mjs](cases/source-cell.mjs) with `node source-cell.mjs`, or [SourceCell.cs](cases/SourceCell.cs) as Program.cs with `dotnet run`.
3. These use the guide's “A formula” pattern, reading the value and the cells used together. Set seed 3, give A1 and A2 the amounts 100 and 200, and use `=IF(RAND()<0.5,A1,A2)`. Read the pair twice.
4. In the Python script also look at the call count in the second example. A worksheet function returns true only on its first call, so this check needs no randomness.

| Reading | Amount | Reported source | Amount in that cell |
|---|---:|---|---:|
| First | 100 | Sheet1!A2 | 200 |
| Second | 200 | Sheet1!A1 | 100 |

**Observed** — All three languages print both wrong pairs. The second Python check shows one call after reading the value 100 and two after asking which cell it came from. The second call selects A2.

**Expected** — 100 can only come from A1 and 200 from A2. The C header describes `dna_formula_reads` as the cells the calculation read. The C# sample even prints “from” between the results. Readers need to know that these properties each run the formula again. Pairing them this way is reliable only if the same inputs and function calls give the same result each time. A fixed seed repeats the sequence, including the extra draw.

**Reproduction** — 2/2 fresh runs in each of Python, Node and C#, with new engines and independent working directories. The Python call-count check also reproduced 2/2. This concerns standalone library formulas.
