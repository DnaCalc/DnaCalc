# The JavaScript catalogue marks eight names available that cannot be imported as functions

**Confusion when choosing the smallest JavaScript library.** Node 25.8.1, Linux x64, `libraries-v0.3.1` at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guide at `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`.

1. Install the released tarball as in `docs/guide/libraries/javascript.md`. Follow the shared guide’s advice to ask the library which functions it can calculate.
2. Run [listed.mjs](cases/listed.mjs) with `node listed.mjs`. It compares entries marked available with exports from dnacalc/functions, replacing dots with underscores as the guide instructs.
3. In the same folder try `node --input-type=module -e 'import { LET } from "dnacalc/functions";'`.

**Observed** — Of 519 available entries, BYCOL, BYROW, LAMBDA, LET, MAKEARRAY, MAP, REDUCE and SCAN are missing as named exports. The import fails with SyntaxError. Both functions.LET and engine.LET are undefined, while `engine.formula("=LET(price,10,price*2)").value` gives 20. The function declarations cover 511 names.

**Expected** — Explain the difference between a formula the engine can evaluate and a function exported for direct calls. The JavaScript guide recommends the smallest import and says the type definitions give every function. Someone using LET needs the formula interface. The C package’s dnacalc_functions.h already explains that restriction. This concerns the missing distinction in the guide, not a request to implement LET as an ordinary call.

**Reproduction** — 2/2 fresh directories and Node processes.
