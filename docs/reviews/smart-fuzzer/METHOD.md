## 30 December 2026, round 4
- In visits 559–583 the engine asked 7,751 questions in 1,351 Excel seconds and settled 39,180 behaviours. Three SEQUENCE refusals had no Excel answer. No new cause was confirmed.
- Financial functions used 370 seconds for 7,773 gains, conditional functions 232 for 1,238 and lambda helpers 99 for 12,767. A first visit can settle many at once.
- The 1,158 targeted comparisons included repeats. GROUPBY gave two new causes in 159 questions and FILTERXML five in 181. Two more came from older TEXT leads from `ordinary` and `related`.
- Earlier probes saved no timings. Arm weights fade and mix local and Excel work. New visits count questions, attempts and gains by generator, splitting each sheet's time evenly.
- Single calls miss edits and re-entry (dc-v3ikr.60 and the independent XLOOKUP case), legacy arrays of references (dc-xiigx) and blanks inside IFNA before `7b845bb04`.
- We took the idea of tracing inputs to their uses from [AutoTest](https://doi.org/10.1109/VLHCC.2006.11). The new `branch` generator reproduced the known FREQUENCY problem ms-histedit twice in Excel.
- Replacing blanks in multi-cell ranges by zeros changed 319 answers before and 534 after in 2,448 local questions per build (17 functions, first 48 each for seeds 1291, 1433 and 1511).
- We dropped positive values for MAX and made TOROW and TOCOL ignore blanks. The latter change alone raised sensitivity from 180 to 206 of 960. Stop when fresh seeds show no gain.
- Checking both spill dimensions cut oversized local results from 32 to zero and raised readable spills from 1,801 to 1,912 in 2,400 TOROW, TOCOL, HSTACK and VSTACK questions.
