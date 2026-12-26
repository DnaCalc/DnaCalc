# calc-value contract

CalcValue supplies the shared worksheet values, identities and coordinates used by CalcFunc and CalcDoc model.

- `CalcValue` combines a `CoreValue` with an optional qualification: a callable, a picture, a cube member
  or set, Excel's overflow number, or the mark of a reference read from text naming its sheet
  (`sheet_named_reference`, which UNIQUE keeps apart). Core values distinguish empty and missing,
  logicals, text, numbers, worksheet errors, arrays and references. Shared payloads are immutable
  (`src/value.rs:584`, `src/lib.rs:9`).
- `IdAllocator` issues generational identities. `CellKey` and `GridArea` use one-based Excel coordinates
  and check the worksheet bounds. A grid area stores its bounds and sheet (`src/id.rs`, `src/grid.rs:90`).
- Callers supply a `NumericMode`. The default is Fast (`src/numeric.rs:62`). Workbook and parameter names
  compare with the folding rules in `src/name_case.rs`.
- Consumers own evaluation, references to workbook contents, and value provenance. The crate's unit tests
  exercise values, coordinates, identities and name comparisons.
- Which numbers, texts and other values Excel can hold, and where it flushes or refuses them, is
  defined by Excel evidence in the semantics atlas ([docs/semantics](../../docs/semantics/README.md));
  the number domain is the topic [numbers at the edges](../../docs/semantics/numbers-at-the-edges.md).
  In short (Excel 16.0.20625): a number is a finite binary64. A computed subnormal is a value that
  formulas produce, pass to function arguments and hold in cells (`NUM.SUBNORMAL.*`); typed
  input, cell writes and file constants hold -0 and subnormals as +0 (`NUM.SUBNORMAL.CELL-WRITE`,
  `NUM.NEGZERO.CELL`), and no worksheet route produces -0 (`NUM.NEGZERO.PRODUCERS`). NaN appears
  only as the qualified Excel overflow number (`excel_overflow_number`). GEOMEAN alone gives an infinity,
  which Excel holds in its cell: here a cell and every argument that takes a number refuse it.

Surface: d5c55beafa7e5c79 at 4fb74eaf
