# An App checks a new quantity against the previous row's limit

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` both paths refused 7 with the new row's limit of 3 and accepted it with 9. The fixed reference and exact boundary also agreed. The rejected submission left the table at two rows.

## Original failure

Submitting a table row can store a quantity above the row's maximum or refuse a quantity within it. The workbook's own validation check flags the accepted quantity as invalid, even after saving and reopening.

## Reproduce

Run the [case](cases/entry.rs) from the repository root. It sends the same two changes as the App through the public workbook port. It does not drive the browser.

```sh
bash docs/reviews/codex/cases/entry.sh relative_limit
```

1. Make a one-column table A1:A2 with heading `Qty` and first quantity 1. Put 9 in C2 and 3 in C3. Leave A3 empty.
2. On A2 set whole-number validation between 1 and `=C2`, with a Stop alert.
3. Submit 7 for the next row. Compare with first resizing the same table to A1:A3 and then entering 7 in A3. Repeat with the limits swapped.

| C2 | C3 | Resize then enter | Submit together |
|---:|---:|---|---|
| 9 | 3 | Refuses 7 | Stores 7 in A3, audit says invalid |
| 3 | 9 | Stores 7, audit says valid | Refuses 7, leaves table at A2 |

**Expected:** A3's relative maximum is C3. Both paths should refuse the first entry and accept the second. A refused submission should add no row. The [App contract](../../design/front-end/MINI_APPS.md#a-form-that-adds-a-row-to-a-list) requires this. The separate entry and `HostState::validation_status` agree. Changing the maximum to `=$C$2` with C2 at 9 makes both accept 7. At the boundary of 3 both accept 3.

In a separate run, Undo removed the invalid row and Redo restored it. The saved XLSX reopened with 7 and the same Stop violation. Inserting above a total row instead of resizing also gave both wrong decisions.

## Where to look

Reproduced on a clean Linux x86-64 build of master `6c40827c21fb1ed10bb8fbfe8c4b6039e3cd1221`, Rust 1.94.1, default host settings, no random inputs. Reviewed `84e7365f1`. The existing new-row test at `crates/calc-skin-host/tests/workbook.rs:14461` passes with fixed limits. The tracker entries dc-7agsh and dc-2cy35 cover rule inheritance and moving rows. I found no prior report about the row used to check the entry.

`apps/dna-kit/src/page/entry.rs:98–112,146–154` sends the resize and typed entry together. **Hypothesis:** `crates/calc-skin-host/src/batch.rs:121–140,3514–3520` asks the old host to check the proposed value at A2. The preview only tells it whether A3 has a rule. `crates/calc-host/src/validation.rs:217–237,936–972` distinguishes a rule's origin from where its formula is evaluated. Check relative list sources and custom rules that refer to cells outside the table too.
