# An App accepts a formula that breaks a fixed Stop rule

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` both paths refused `7` and `=6+1` and accepted `=2+1`. The combined command added no row on refusal.

## Original failure

An entry form refuses a quantity of `7` but stores `=6+1` in the same field. The workbook flags the new row as invalid. This happens with a fixed limit, independent of [which row supplies a relative reference](entry-relative.md).

## Reproduce

Run the [case](cases/entry.rs) from the repository root. It uses the App's workbook port, without the browser.

```sh
bash docs/reviews/codex/cases/entry.sh formula_limit
```

1. Create a one-column table A1:A2 with heading `Qty` and first quantity 1. Give A2 a whole-number rule from 1 through 3 with a Stop alert. Leave A3 empty.
2. Submit `=6+1` for the next row by sending the table resize and typed entry in one batch. Let calculation finish.
3. From the same starting workbook, send the resize and typed entry separately. Repeat with a literal and a formula on the boundary.

| Entry | Resize then enter | Submit together |
|---|---|---|
| `7` | Refused | Refused, no row added |
| `=2+1` | Valid | Valid |
| `=6+1` | Refused | Stored in A3, validation reports Invalid (Stop) |

**Expected:** refuse `=6+1` and add no row. The [entry form contract](../../design/front-end/MINI_APPS.md#a-form-that-adds-a-row-to-a-list) requires that a refused entry stay in its field. Ordinary entry checks this formula, and the inherited rule on A3 fails the workbook's own audit. Neither a relative reference nor another submitted value is needed.

In separate checks on `6c40827c21fb1ed10bb8fbfe8c4b6039e3cd1221`, inserting above a totals row also accepted the formula. Undo removed the entry, Redo restored it, and the violation persisted after saving to XLSX, reopening and running Calculate Full.

## Where to look

Reproduced on clean Linux x86-64 master `d8235ca465ca2e3b5266fb1b7eb943821afb5b83`, Rust 1.94.1, default host settings, no random inputs. Reviewed `84e7365f1`. The new-row test at `crates/calc-skin-host/tests/workbook.rs:14461` covers literals. I found no formula case in the earlier reviews or tracker entries on row inheritance and insertion (dc-7agsh, dc-2cy35).

`apps/dna-kit/src/page/entry.rs:98–112,146–154` sends the table change and typed entry together. **Hypothesis:** `crates/calc-skin-host/src/batch.rs:128–140` excludes formula inputs from the new row check. Ordinary validation at `crates/calc-host/src/session.rs:3737–3753` sees the old table, where A3 has no rule. Compare `crates/calc-host/src/validation.rs:545–574` for evaluating a proposed formula. Check rules depending on a second field submitted as a formula as well.
