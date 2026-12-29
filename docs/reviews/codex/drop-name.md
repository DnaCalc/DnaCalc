# A drop-down linked by name overwrites a formula on the wrong sheet

**Open · 2026-12-29 · DNA Calc**

Choosing Blue should write 2 to Results. Instead it replaces **an unrelated formula on Data** with the number 2. The macro finishes without error. The formula is still missing when the saved copy opens.

## Reproduce

Run the [two macros](cases/drop-name.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh drop-name
```

1. In `Data!C5` put `=30+5`. In `Results!C5` put 1 and give it the workbook name `Choice2`.
2. Insert a row at the top of Results. Check `Names("Choice2").RefersTo`: it now points at `Results!$C$6`.
3. Create a Forms drop-down on Data with two items. Set `LinkedCell` to `Choice2` and select item 2. Read the two cells, save a copy as XLSM and read them again in that copy.

Clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, in-memory workbook, en-US, ordinary macro host defaults, interpreter and JIT requests. Both gave these results before and after reopening:

| Name supplied | Name points to | Results!C6 | Data!C5 |
|---|---|---:|---|
| `Choice` | `Results!$C$6` | 2 | `=30+5` |
| `Choice2` | `Results!$C$6` | **1** | **2** |

**Expected:** both names designate the very same cell. Only Results!C6 should change. The host explicitly says [a name stays as it is](../../../crates/calc-host/src/sparklines.rs#L37-L43). Linking `Choice2` before inserting the row, or using `Results!$C$6` after inserting it, also gave the expected result. This comparison does not need an assumption about how Excel displays a link.

The saved `xl/workbook.xml` still defines `Choice2` as `Results!$C$6`. But `xl/ctrlProps/ctrlProp.xml` and `xl/drawings/vmlDrawing.vml` both store `$C$5` without a sheet. Data's worksheet XML has `<c r="C5"><v>2</v></c>`, with no formula. Results still has 1 at C6. The effect already occurs before saving, distinct from dc-ruhws's outstanding check of how Excel opens saved controls.

## Where to look

[Setting the link](../../../crates/calc-host/src/automation/drawing_facts.rs#L2488-L2508) calls [stored_reference](../../../crates/calc-host/src/sparklines.rs#L39-L63). It works back from C6 to C5, tests for a digit in the supplied text, and takes any sheet qualifier from that text. `Choice2` has a digit but no `!`. The resulting `$C$5` [resolves on the control's own sheet](../../../crates/calc-host/src/sparklines.rs#L28-L34), where [the selection writes its number](../../../crates/calc-host/src/sparklines.rs#L397-L412).

Check `ListFillRange` on the same path. In a separate comparison the two-item list named `Itemsname2` on Results also became a local range and its second label came back empty. Moving, resizing or fixing the control in place made no difference to the lost references.
