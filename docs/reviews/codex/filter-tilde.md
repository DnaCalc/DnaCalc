# A space changes which code a filter finds

**Open · 2026-12-29 · DNA Calc**

Filter a list for two tildes. DNA Calc includes one of the two matching orders and one order for a different code. Both SUBTOTAL formulas give 12 instead of 24. Counting the visible orders alone misses the error.

## Four orders distinguish the rows

Put Code and Amount in A1:B1. Fill the next four rows as follows. Here `␠` stands for one ordinary space.

| Row | Code | Amount | Visible with `=~~` | Expected |
|---|---|---:|---|---|
| 2 | `~` | 2 | No | No |
| 3 | `~␠` | 4 | Yes | No |
| 4 | `~~` | 8 | Yes | Yes |
| 5 | `~~␠` | 16 | No | Yes |

In D1 and E1 enter `=SUBTOTAL(9,B2:B5)` and `=SUBTOTAL(109,B2:B5)`. Filter Code using a custom equality condition. A single tilde gives 6. Two give **12** (`4028000000000000`), unchanged by full calculation. Adding one space at the end of the two-tilde condition gives **6**. Adding `*` instead gives 30.

The [filter rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L51) ignores spaces around the cell text. Even without choosing a meaning for `~~`, rows 2 and 3 must agree, as must rows 4 and 5. With no wildcard, the [literal comparison](../../../crates/calc-func/src/catalogue/conditional.rs#L1435-L1446) keeps both tildes. The two unpadded rows already follow it.

Excel 16.0.20729.20116 recorded the controls separately. In [creator-filterkey-literal](../../../crates/calc-host/tests/fixtures/engine/creator-filterkey-literal/excel.json), step 3, `=~~` excludes the single tilde. In [creator-filterkey-spaces](../../../crates/calc-host/tests/fixtures/engine/creator-filterkey-spaces/excel.json), steps 1 and 2, both `=a` and `=a␠` include the padded and unpadded a's. Neither recording covers this combination. The expected consistency here follows DNA Calc's own rule.

## Reproduce

Run the [case](cases/filter-tilde.json) from the repository root. The output includes only changes.

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/filter-tilde.json --count 0 --out target/filter-tilde.txt
cat target/filter-tilde.txt
```

Verified on an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation, en-US. The checker reported no discrepancy in 142 comparisons, one left out. The same split occurred with `a~~` in an ordinary range and a table, for typed codes and formulas returning those codes, including after reopening XLSX and reapplying the filter. No matching tracker entry or review found. The dc-971p.37 [existing test](../../../crates/calc-host/tests/round_trip.rs#L33928-L33932) checks spaces and tildes separately. Reviewed `c2542bb04`.

**Hypothesis:** [CustomTerm::of_text](../../../crates/calc-host/src/filter.rs#L891-L928) sends unpadded text to the [ordinary plan](../../../crates/calc-host/src/filter.rs#L1298-L1306). For padded text its own matcher consumes a tilde as an escape even without `*` or `?`. Check `<>` and a tilde followed by an ordinary letter too.
