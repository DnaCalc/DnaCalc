# An unused form makes a macro write a page count instead of sales

**Open · 2026-12-29 · DNA Calc**

A report macro writes **2 instead of 175** to A1 and completes successfully. The only difference between the working and failing projects is the name of a page or its control on a form the macro never opens. Reading the same property of the same object through a second variable still writes 175 to B1.

## Reproduce

Run the [in-memory project](cases/page-members.rs) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh page-members.rs
```

1. Give a `Statement` class a read-only `Sales` property returning 125 + 50 and a `Pages` function returning 2 for the Sales section.
2. In a standard module declare `Report` and `SameReport` as `Statement`. Create one instance and assign both variables to it. Write `Report.Sales` to A1 and `SameReport.Sales` to B1.
3. Include a `Picker` UserForm with an empty code module and a MultiPage with two pages. Vary only the control and first page names. Run `Module1.WriteSales` on a new sheet each time.

Clean isolated DNA Calc master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, default host options, Guarded, 1,000,000 steps. Both interpreter and JIT requests gave the same stored numbers, checked by bits:

| Control | First page | A1 | B1 |
|---|---|---:|---:|
| Tabs | Sales | 175 | 175 |
| Report | Other | 175 | 175 |
| Report | Sales | **2** | 175 |

**Expected:** both writes read the same constant property, so both cells must contain 175. No code refers to `Picker` or calls `Pages`. The case tests DNA Calc's own workbook host, without opening a real Excel session. It doesn't depend on the display or on the selected page.

## Where to look

The [project loader](../../../crates/calc-host-vba/src/lib.rs#L1369-L1378) takes page names from all form designs and transforms every module before distinguishing a form from a standard module. [pages_by_name](../../../crates/calc-vba/src/calcforms.rs#L678-L709) turns the matching spelling `Report.Sales` into `Report.Pages("Sales")` without checking the declared type of `Report`. This accounts for both the 2 and the unchanged second cell. It happens before the choice of execution backend.

The [existing test](../../../crates/calc-host-vba/tests/userforms.rs#L418-L445) exercises actual pages. Check unrelated local variables and class members with the same spelling as well. The file loader and this case [both use prepare_project](../../../crates/calc-host-vba/src/lib.rs#L903-L914); the case supplies the design directly through [prepare_with_forms](../../../crates/calc-host-vba/src/lib.rs#L1209-L1231). File import and editing VBA source on disk were not tested here.
