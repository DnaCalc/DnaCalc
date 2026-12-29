# The workbook says a division by zero rises

**Open · 2026-12-29 · DNA Calc**

A client asking how a result would change gets a definite direction when the result is `#DIV/0!`. The worksheet itself reports the error correctly. This is a defect in the workbook query. I have not established a wrong label on a complete loop in the Model map for this case.

## Two formulas, one input

Enter `1` in A1, `=1/A1` in A2 and `=A1*2` in A3. After each calculation, ask `WorkbookQuery::Responses` about A2 and A3 with respect to A1. Change A1 to 0, then to −1.

| A1 | A2 | Response for A2 | Expected | Response for A3 |
|---:|---:|---|---|---|
| 1 | 1 | Falls | Falls | Rises |
| 0 | #DIV/0! | **Rises** | Unknown | Rises |
| −1 | −1 | Falls | Falls | Rises |

The [public response contract](../../../crates/calc-skin/src/workbook.rs#L3358-L3366) specifies `Unknown` when the input or the result is not a number. Zero is a good input to A3. A2 has no number to increase from. The [existing test](../../../crates/calc-skin-host/tests/workbook.rs#L14336-L14373) checks text on both sides of the current value, but misses a nonnumeric result only at the current value.

From the repository root with Bash and the project toolchain, run the [case](cases/entry.rs):

```sh
bash docs/reviews/codex/cases/entry.sh undefined_response
```

The case checks calculated provenance, the error code and the number bits. Separately, at zero `=IF(A1=0,"off",A1)` gave `Rises` and `=IF(A1=0,NA(),-A1)` gave `Falls`. A formula returning text on both sides gave `Unknown`.

**Hypothesis:** [HostState::response](../../../crates/calc-host/src/response.rs#L13-L23) checks the current input and two trial results, skipping the current result. At zero the trials compare −10,000 with 10,000 across the division by zero. The [query](../../../crates/calc-skin-host/src/query.rs#L2328-L2343) maps that increase to `Rises`. Check a result that becomes nonnumeric after an edit as well as one that starts out that way. This needs no missing function or fallback, unlike [the reversed loop](feedback-direction.md).

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation, no iteration or add-ins. Reviewed `9e19a1a0a`. No matching tracker entry, report or engine fixture found.
