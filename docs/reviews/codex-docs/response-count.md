# Two scores in a three-row column can look like a 100% response rate

**Wrong data if a script checks completeness before exporting.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh directory install the Node package as in `docs/guide/libraries/javascript.md`. Run [response.mjs](cases/response.mjs) with `node response.mjs`.
2. Start with the three-row column `[12, , 18]` where the second person skipped the question. Compare COUNTA, ROWS and COUNTBLANK called directly on the array. Repeat with an explicit `undefined` in the middle.
3. The script writes each column to A1:A3, calls `=COUNTA(A1:A3)` in B1 and divides by ROWS in B2. Compare the reopened results with the direct calls. Repeat with `null` in the middle.
4. For Python install the released wheel and run [response.py](cases/response.py) with `python3 response.py`. The corresponding inputs are dnacalc.Missing and None.

**Observed** — With a skipped slot, undefined or Missing, direct COUNTA reports **3 out of 3**. COUNTBLANK finds one blank. Reading the saved column gives an empty A2, a count of **2** and a rate of **66.7%**. Passing the same data as Cells also gives 2. With null or None all the counts agree.

**Expected** — The JavaScript guide distinguishes an empty cell from an omitted argument. It leaves open what a missing element inside a flat column means. A skipped response should not count as an answer for an import check. This may be an intentional difference between function arguments and worksheet cells. Warn readers that a sparse array can give different counts before and after export. To represent blank rows consistently, fill the slots explicitly with null in JavaScript or None in Python.

**Reproduction** — 2/2 fresh directories and processes per language. The explicit blank controls passed each time.
