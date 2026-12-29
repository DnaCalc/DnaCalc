# A What-if trial totals 75, but keeping it gives 36

**Open · 2026-12-29 · DNA Calc**

With inputs on five sheets, **Keep** saves the two values you tried. What-if reads back only the first one. The saved case shows 36 instead of 75 and **Enter in cells** puts that partial case into the workbook. Only two sheets need changes. The other three just supply numbers to the sum.

## Reproduce

Run the [test](cases/scenarios.rs) with Bash, jq and Rust from the repository root. The [runner](cases/scenarios.sh) uses the native What-if view and workbook service, including the actual trial, case and worksheet reads. It does not simulate browser clicks.

```sh
bash docs/reviews/codex/cases/scenarios.sh fifth
```

1. Put 2, 3, 5, 7 and 11 in A1 on Sheet1, Site2, Site3, Site4 and Site5, respectively. Put `=A1+Site2!A1+Site3!A1+Site4!A1+Site5!A1` in Sheet1 B1. The result is 28. What-if offers all five inputs.
2. Try 10 for the first input and 50 for the last. **You try** gives 75. Keep it as Busy. Independently read the scenarios on every sheet. Both saved numbers are there, and the workbook still totals 28.
3. Read Busy and choose **Enter in cells**. Repeat with the fifth number in Sheet1 A2 instead, adjusting only the last reference.

| Inputs across | You try | Changes stored / read back | Busy | Last input and total after Enter |
|---|---:|---:|---:|---|
| Four sheets | 75 | 2 / 2 | 75 | 50 and 75 |
| Five sheets | 75 | 2 / 1 | 36 | 11 and 36 |

The missing 39 is exactly the change from 11 to 50. A separate check with all five inputs changed gave 150 in the trial and 111 in the saved case. After Undo of Enter, deleting Busy in the two-change example left the Site5 scenario behind. Neither run reported a refusal.

## The saved case should reproduce the trial

The [design](../../design/front-end/WHAT_IF.md#4-where-things-are-kept) says the view joins same-name scenarios on different worksheets. Here it saves both without complaint. Even if a limit on reading sheets is wanted, silently presenting and entering only part of a saved case gives a wrong result.

`apps/dna-view-whatif/src/reading.rs:22–23,408–438` allocates four scenario reads and assigns one per sheet **holding inputs**, including sheets with no case. `edits.rs:30–50` writes the whole case. `acts.rs:10–22` and `edits.rs:52–63` enter or remove just the pieces read back. Check a case confined to the fifth input sheet and changes in input ranking as well. This differs from [clearing a saved value](scenario-clear.md), where the unwanted number is still stored and read on just two sheets.

Verified on a clean isolated build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, default workbook settings, no random inputs. Reviewed `17490b06b` and `eb0fda336`. The [existing test](../../../crates/calc-skin-host/tests/workbook.rs#L14403-L14455) uses one sheet. No prior report or equivalent engine fixture found.
