# The JavaScript package advertises array-like input but rejects an indexed list of prices

**Confusion when importing data.** Node 25.8.1 on Linux x64. npm archive from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. JavaScript guide at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Put the release tarball in a fresh folder and run `npm install ./dnacalc-*.tgz` as in `docs/guide/libraries/javascript.md`.
2. In node_modules/dnacalc, follow the type of Workbook.set in index.d.ts and SUM in functions.d.ts back to Input in formulas.d.ts. It includes `ArrayLike<CellInput>`.
3. Copy [array-like.mjs](cases/array-like.mjs) into the folder containing node_modules and run `node array-like.mjs`. This uses the guide's two prices in an object with entries 0 and 1 and length 2. Compare the original with the same data passed through Array.from and Float64Array.from.

**Observed** — Both SUM and writing B1:B2 reject the indexed object with “a cell cannot hold [object Object]”. Both conversions work, giving 40.49 to the cent and the expected 18.50 and 21.99 in the two rows.

**Expected** — The guide sends developers to the type definitions for accepted arguments. Readers need to know that an object with a length and indexed numeric entries can still be treated as a single cell. Converting it to an array first works. This is a mismatch between the published declaration and the JavaScript calls.

**Reproduction** — 2/2 independent local npm installations and Node processes. Checked the declaration by inspection. TypeScript compilation not checked: needs a download.
