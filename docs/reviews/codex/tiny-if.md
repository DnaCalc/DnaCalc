# The workbook checker rejects the correct branch of IF

**Open · 2026-12-30 · review tooling**

The workbook fuzzer reports a wrong result for a single `IF` formula that follows the recorded Excel rule. It expects 1 where the worksheet correctly gives 0. The false alarm also appears in a depreciation workbook, alongside a real difference in the charge itself.

## Reproduce with one formula

Enter `=IF((1.0625-2^-52)*2^-1022-2^-1022,1,0)` in C3 of an empty sheet. From the repository root, run the [case](cases/display-twin.sh#L16-L24) with Bash, jq and Rust:

```sh
bash docs/reviews/codex/cases/display-twin.sh tiny-if
```

The script prints the calculated cells, then runs `explained` and exits 1. The first two sheets put the condition in B1 and use `=IF(B1,1,0)`. The last puts the second condition directly inside IF. No save, edit or depreciation function is needed for the warning.

| Condition | Calculated B1 bits | Calculated C3 | Checker expects |
|---|---|---:|---:|
| `1.0625*2^-1022-2^-1022` | `0001000000000000` | 1 | 1 |
| `(1.0625-2^-52)*2^-1022-2^-1022` | `0000ffffffffffff` | 0 | 1 |
| Same, inline | No B1 | 0 | 1 |

**Expected:** accept both branches or [skip a case the checker cannot judge](../../design/workbook-fuzzer.md#what-is-checked). The conditions are adjacent subnormal numbers, smaller than the smallest positive normal number. The [Excel measurements](../../semantics/numbers-at-the-edges.md#L42) and [formula tests for this pair](../../../crates/calc-fml/tests/numbers_at_the_edges.rs#L952-L977) put the first at the lowest positive TRUE and the second at the highest positive FALSE. Zero, the next number above the boundary and a negative subnormal all passed as controls.

## What the larger case shows

At step 2 of [ms-dep-threshold](../../../crates/calc-host/tests/fixtures/engine/ms-dep-threshold/excel.json#L5-L13), Excel keeps B1 and C3 at zero. DNA Calc calculates B1 as `0000ffffffffffff` and C3 as zero. The [recorded DDB discrepancy](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#depreciation-at-the-limits-of-binary64) does not establish how IF should read that nonzero input. The pair above isolates it.

The [checker for IF](../../../tools/workbook-cases/src/fuzz/explain.rs#L1130-L1142) calls [a test for any nonzero number](../../../tools/workbook-cases/src/fuzz/explain.rs#L440-L449). The [worksheet test](../../../crates/calc-func/src/coerce.rs#L215-L223) distinguishes the two inputs. With `=1.03125*2^-1022-2^-1022` in B1, the checker also rejected FALSE from `AND(B1)` and `OR(B1)` and TRUE from `NOT(B1)`. Check both [individual arguments and ranges](../../../tools/workbook-cases/src/fuzz/explain.rs#L1166-L1184). This differs from [the IFERROR warning](overflow-reader.md): all inputs here are finite.

Reproduced on a clean isolated build of `df26904663ca356d8e2217c9f84227b7cc408e0c`, Linux x86-64, Rust 1.94.1, default settings, no random inputs. No matching checker report found in either tracker or review index.
