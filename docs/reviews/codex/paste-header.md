# Pasting a table heading and formula together leaves the old number under the new formula

**Open · 2026-12-29 · DNA Calc**

In manual calculation a pasted `=61+6` shows **17**, the value of the formula it replaced. A new `=A2+1` then shows **18 instead of 68**. Both values are marked stale. The pasted formula has no precedents, and the clipboard supplied text only.

## The original case passes, but Total still fails

[7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) fixes the original Price case. The same paste still fails on clean master `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux x86-64, automatic until the switch to manual. No random inputs. Run the command below. The eighth example fails after seven controls pass.

Use **Total** in A1, 11 and 6 in C2:D2 and `=SUBTOTAL(9,C2:D2)` in A2. Make A1:A2 a table. Follow steps 2 and 3 below. A2 shows 17 immediately and on Redo. D1 shows 18 until Calculate Full, when A2 and D1 give 67 and 68. Change only A1 from Total to Price before making the table, or paste the two lines separately, and the correct values appear immediately.

The word Total in `SUBTOTAL` does not refer to the heading. The [test for a formula following a rename](../../../crates/calc-host/src/session.rs#L4071-L4090) looks for the old heading anywhere in the previous formula, ignoring case. The same failure occurs with a heading of `11` above `=11+6`. This is the original fault under a narrower condition.

## Reproduce the original failure

Run the [case](cases/entry.rs) from the repository root. It sends the same two plain-text fields as the grid through the workbook port. No browser or system clipboard is needed.

```sh
bash docs/reviews/codex/cases/entry.sh paste_header
```

1. Enter `Price` in A1 and `=11+6` in A2. Make A1:A2 a table with headers. A2 shows 17. Switch to manual calculation.
2. Paste two lines of plain text starting at A1, `Amount` then `=61+6`. A2 now holds `=61+6` but still shows 17. Undo restores `=11+6` and 17. Redo restores `=61+6` and 17.
3. Enter `=A2+1` in D1. It shows 18. Calculate Full gives 67 and 68. Omitting Undo and Redo also gave 17 and 18 before recalculation.

| Change from the failing case | A2 after paste | A2 after Redo | New D1 |
|---|---:|---:|---:|
| None | 17 | 17 | 18 |
| Paste the heading, then the formula separately | 67 | 67 | 68 |
| Keep the heading `Price` | 67 | 67 | 68 |
| Start with the number 17 instead of `=11+6` | 67 | 67 | 68 |
| Use automatic calculation | 67 | 67 | 68 |

**Expected:** the new formula gets its own value, 67, and the new reader sees it. The [host's entry rule](../../../crates/calc-host/src/session.rs#L4080-L4087) excludes the preceding formula's value. [Plain clipboard text](../../../crates/calc-host/src/session.rs#L3545-L3551) is read as typed. The [manual-entry recording](../../../crates/calc-host/tests/fixtures/engine/manual-entry/excel.json) shows an existing formula being replaced and evaluated at step 3. That recording covers entry, not this combined paste. The four controls and the host rule establish the defect without assuming an Excel answer for the combination.

## Where to look

Reproduced on clean Linux x86-64 master `ef08af54e472b324117977868247f61128ba1b00`, Rust 1.94.1, default host options, no random inputs. The case compares formula text and numeric bits. The final assertion fails on the combined manual paste after all four controls and the full calculation agree.

`apps/dna-kit/src/system_clipboard.rs:208–231` sends one `PasteText` per field in one batch. `crates/calc-skin-host/src/batch.rs:1365–1389` prepares the entries. **Hypothesis:** `crates/calc-host/src/session.rs:4184–4203,4571–4595` treats the whole edit as a rename, keeping old formula values for cells that merely followed the new name. It also keeps the old value where the paste actually replaced a formula. Check styled clipboard fields and replacements next to a header too.

The table-edge test at `crates/calc-skin-host/tests/workbook.rs:13057–13124` uses text under the renamed heading. The tracker covers refused Redo (dc-hw4li, dc-hkebk), renames alone (dc-v3ikr.57) and carrying a copied source value (dc-brv78). Here Redo succeeds, and there is no copied source value. I found no matching earlier review.
