# Inserting a column disconnects a view from its whole column

**Open · 2026-12-29 · DNA Calc**

A view bound to `Sheet1!B:B` loses access to its source after inserting a column at A. Undo restores the binding. Redo breaks it again, and saving and reopening the XLSX keeps it broken. A view bound to the same cells as `Sheet1!B1:B1048576` keeps working.

## Reproduce

Run the [workbook port test](cases/entry.rs) from the repository root with a fresh build directory:

```sh
bash docs/reviews/codex/cases/entry.sh whole_column_binding
```

1. Enter 7 in B1. Resolve the whole column, bind an anchor to it and store that anchor and its matching address together in a view document. Check that the saved pair resolves and the same anchor with `Sheet1!C:C` does not.
2. Insert the entire column A. Ask for the view document and resolve its stored pair. Also ask for the same anchor with `Sheet1!C:C`.
3. Undo, Redo, save to memory and open the saved workbook in a new session. Repeat the checks. Run both spellings from separate blank workbooks.

| Starting address | Stored after the insert and on reopen | Stored pair resolves | Same anchor with `Sheet1!C:C` resolves |
|---|---|---|---|
| `Sheet1!B1:B1048576` | `Sheet1!C1:C1048576` | Yes | Yes |
| `Sheet1!B:B` | `Sheet1!B:B` | No | Yes |

Both bindings should still resolve. Either spelling of the new column would work. This tests a document supplied through the supported view interface. It does not establish that the App's range picker writes the shorthand.

## Why the anchor and address should agree

The [view contract](../../design/front-end/SKIN_ARCHITECTURE.md#L782) requires a matching address to follow its anchor in the same edit. `crates/calc-session-types/src/source_address.rs:83–101,145–167` accepts both whole columns and whole rows. The check at `crates/calc-skin-host/src/query.rs:401–422` correctly refuses a pair whose address and anchor no longer match. No external edit or uncertain relocation is involved here.

**Hypothesis:** `crates/calc-doc-model/src/view_part.rs:431–446,537–545` checks the old address using two cell addresses without expanding whole columns or rows. A separate check with `$5:$6` and a row insertion also left the old address behind. Check deletion and movement of those ranges too. Preserve the refusal for an address that already disagreed with its anchor before the edit.

Verified on a clean isolated build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, default workbook and save settings, no random inputs. Reviewed `b65443869`. I found no earlier report of the whole-column case in the tracker or reviews.
