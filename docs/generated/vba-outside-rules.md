# Rules by which DNA Calc refuses an outside object

Generated from `crates/calc-vba/src/runtime/outside_rules.rs`; do not edit. Run
`DNACALC_WRITE_GENERATED=1 cargo test -p calc-vba outside_rules` to write it.

The contract is [OBJECT_MODEL.md](../architecture/OBJECT_MODEL.md) 8a. The Guarded level's denials are
the policy's, listed there. Everything else on this route is answered by CalcVBA or the COM server.

| Rule | Error | Refuses | Why | Excel | Bead |
|---|---|---|---|---|---|
| no-such-class | 429 | `New` or `CreateObject` of a class that is neither DNA Calc's nor a portable class | Platform: Linux, macOS and the browser have no system COM | The same error for a class that is not registered | dc-loed5 |
| no-running-object | 429 | `GetObject(, class)` | Platform: Linux, macOS and the browser have no system COM | The same error when no instance runs | dc-dhaui |
| no-file-object | 432 | `GetObject(path)` | Platform: Linux, macOS and the browser have no system COM | The same error for a file no class opens | dc-dhaui |
| no-native-object | 429 | Taking over an `IDispatch` pointer, such as one a `Declare` returned | Platform: Linux, macOS and the browser have no system COM | Takes it | dc-jhrky |
| no-outside-events | 438 | Reading or ending an event subscription on an outside object | Platform: Linux, macOS and the browser have no system COM | Delivers the event | dc-o1mu7 |
| no-type-library | 438 | Reading a registered type library while the program runs | Platform: Linux, macOS and the browser have no system COM | Reads it | dc-gzua2 |
| not-our-object | 438 | A call on an object that is not DNA Calc's where no system COM could own it, or on one of ours whose workbook has closed | Safety: DNA Calc answers only for its own live objects | Does not meet the first; raises an Automation error for the second | dc-jhrky |
| no-native-dispatch | 438 | Passing one of DNA Calc's objects to a native function as an `IDispatch` pointer | Not built yet for native functions. Outside COM objects do get our objects, and can call their members | Passes it | dc-jhrky |
| not-a-typed-receiver | 429 | An outside object as the receiver of a call on the typed worksheet-function route | Internal: a project that uses outside objects runs on the general route | Has one route | dc-jhrky |
