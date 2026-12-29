# A totals row silently sums the wrong column

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` the new total showed `=SUBTOTAL(109,[NetPay])` and calculated 2 from the second column.

## Original failure

Reproduced on a clean build of master `846a73c0e7c8b2a642a6b65382c45df6b3a59cbb`. Found while checking table growth in `7335367b6`. The whitespace comparison predates that change (`466195a19`).

A table has two different columns, **Net Pay** and **NetPay**. The first data row holds 1 and 2. Type `=SUBTOTAL(109,Sales[NetPay])` into A3 just below the first column. DNA Calc creates a totals row and changes the formula to sum **Net Pay**. The result looks like an ordinary total. No error tells the user it now reads different data.

## Reproduce

The [case](cases/subtotal-space.json) needs two columns, one data row and one entry. From the repository root, run

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/subtotal-space.json --count 0 --out target/subtotal-space.txt
grep 'S!A3' target/subtotal-space.txt
```

A3 shows `n:3ff0000000000000 calculated =SUBTOTAL(109,[Net Pay])` (1). Expect `n:4000000000000000` (2), the only value in the column the user named. A reference can drop the table qualifier inside its table. The space inside the column name is significant.

## Controls

Change just one thing in the case and run the same command. For the second row below, read A4.

| Change | Result |
|---|---|
| Append `+0` to the formula in A3 | 2, references `[NetPay]` |
| Type the original formula in A4 | 2, references `Sales[NetPay]` |
| Change A1 to `Tax` | 2, references `[NetPay]` |
| Name the two columns `NetPay` and `Net Pay`, and ask for `[Net Pay]` in A3 | 1, again the wrong column |

The `formula` operation and the `type` operation show the same fault. The runner's ordinary consistency checks pass on the small case. They agree on the rewritten formula. The comparison with the original input catches the error.

## Likely cause

In `crates/calc-host/src/tables.rs:2815–2825`, `total_function` drops **all** whitespace before comparing the entered expression with the built-in total for the current column. That also erases spaces between brackets. `total_row_entered` (2211–2226) goes through `keep_total` (2731–2750), which records the match as a built-in sum and replaces the original input. `total_input` (895–915) generates a reference from the position of the total.

Check the seven other built-in SUBTOTAL choices in the same matcher and edits to existing totals. Searched the trackers, earlier reviews and engine scenarios. No matching case found. This proof uses the two distinct column identities and numeric controls within DNA Calc.
