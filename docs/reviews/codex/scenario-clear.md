# Clearing a What-if value can leave it in the saved case

**Open · 2026-12-29 · DNA Calc**

Clear 50 from a case so it will use the worksheet's 7 again. If this was the last value for that sheet, the case still says 50. **Enter in cells** then overwrites the 7 with 50. The result is 60 instead of 17.

## Reproduce

Run the [test](cases/scenarios.rs) from the repository root with Bash, jq and Rust. The [runner](cases/scenarios.sh) adds the test to a build copy of the What-if view. It uses the table's actual change handler, lets the view and native workbook service exchange packets, then reads both the saved scenarios and the cells. I did not drive a browser.

```sh
bash docs/reviews/codex/cases/scenarios.sh clear
```

1. Put 2 in Sheet1 A1, 7 in Costs A1 and `=A1+Costs!A1` in Sheet1 B1. The sum is 9.
2. Keep a case called Busy with inputs 10 and 50. Its sum is 60. In the **Busy** column clear the 50, leaving the 10. Leave the field to commit the change.
3. Check Busy, then choose **Enter in cells**. Repeat with the second input in Sheet1 A2 and the sum `=A1+A2`.

| Where the inputs live | Saved Busy values after clearing | Busy result | Second input and sum after Enter |
|---|---|---:|---|
| One sheet | 10 | 17 | 7 and 17 |
| Two sheets | 10 and 50 | 60 | 50 and 60 |

The worksheet still showed 9 before Enter in both runs. In a separate check I saved a new XLSX just after clearing, before Enter. Reopening it still gave 50 in the Costs scenario. Undo after Enter restored 9 on both paths. Redo gave 17 on one sheet and 60 on two.

## The cleared input should follow the worksheet

The [table handler](../../../apps/dna-view-whatif/src/table.rs#L184-L197) explicitly says an empty entry leaves the cell as the worksheet has it. It refuses to clear the last value of the **case**. Here the case still has 10. The [design](../../design/front-end/WHAT_IF.md#4-where-things-are-kept) joins same-name scenarios into a single case across sheets.

`apps/dna-view-whatif/src/edits.rs:17–50` groups the remaining values by sheet and edits only those sheets. No edit removes Busy from Costs when it no longer has a value. `reading.rs:408–438` then joins the old 50 back in. `edits.rs:59–69` writes the joined values into cells. Also check replacing an existing case with a trial that uses fewer sheets. The [existing port test](../../../crates/calc-skin-host/tests/workbook.rs#L14437-L14455) reduces two changing cells to one on a single sheet.

Verified on a clean isolated build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, default workbook settings, synthetic numbers, no seed. Reviewed `b61a65dda`, `17490b06b` and `eb0fda336`. No prior report or equivalent engine fixture found.
