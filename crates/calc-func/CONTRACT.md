# calc-func contract

CalcFunc owns worksheet-function semantics. It shares CalcCatalogue declarations and CalcValue types.

- Resolve a call by ID, spelling and notation or add-in name. The result is a `FunctionCallTarget` with
  metadata for argument demand, entry rules and result form (`src/catalogue.rs:446`, `src/catalogue.rs:576`).
- Execute through `invoke`. The caller supplies prepared arguments, evaluation services and scratch.
  Reference reads, workbook facts and other host services come through that context. Worksheet errors are
  values and unavailable evaluation behavior is a typed fault (`src/call.rs:615`).
- `Processor` chooses whose last bits a calculation has: the machine's, or a software model of Intel's or AMD's
  processors. It gives the `NumericMode` that travels with the evaluation services (`src/processor.rs`, dc-vnkxi).
- `ExcelVersion`, in the calculation's environment, chooses the version of Excel whose answers the functions give, the
  newest known by default. `src/excel_version.rs` has the one list of changes between versions
  (docs/design/excel-versions.md).
- The crate has no formula parser or dependency graph. Resumable function entries attach a start kernel
  to the same invocation route (`src/call.rs`, dc-kapl.2.2).
- A function reads its numbers through `Read` (`src/catalogue/kit.rs`, dc-6tn5f). Arguments convert in turn and
  the first error or failed conversion is the result. A number past the double range converts like any other and
  is judged once every argument is read: `judged` gives #NUM!, `judged_as` another code, and `stored` hands it to a
  kernel that decides it. A function whose order or judging differs says so where it calls the reader.
  `tests/argument_reading.rs` holds Excel's answers.
- `tests/witnesses.rs` exercises bit comparisons on pinned Excel results. The live corpus and witness judge
  use the same function entry. Remaining numerical differences are tracked in dc-j9k.

Surface: 237d8f2155b32621 at 4fb74eaf
