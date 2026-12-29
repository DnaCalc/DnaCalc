# A copied checkbox points to an amount instead of the flag above it

**Open · 2026-12-29 · DNA Calc**

After a row insertion, a macro that follows `LinkedCell` on a copied sheet reads **35 instead of False**. Saving and reopening makes the address right again. A macro that used the wrong value before saving would have no warning.

## Reproduce

Run the [worksheet macro and host case](cases/copy-link.rs) from DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh copy-link.rs
```

1. Put False in Results!C5 and `=30+5` in C6. On Month add an ActiveX checkbox linked to `Results!C5`. Save and reopen the XLSM.
2. Insert row 1 on Results. Copy Month immediately after itself. Only Results has had a row inserted.
3. For each checkbox read `link = box.LinkedCell` and `Application.Range(link).Value2`. Repeat after saving and reopening. Compare with a fresh run that also reopens between insertion and copying.

| When read | Month | Month (2) |
|---|---|---|
| Immediately after copying | Results!C6: False | **Results!C7: 35** |
| Reopen afterwards | Results!C6: False | Results!C6: False |
| Reopen before copying | Results!C6: False | Results!C6: False |
| Reopen both times | Results!C6: False | Results!C6: False |

**Expected:** the flag moved down one row to C6. Copying Month does not copy or change Results. Both controls should still refer to the same flag, as they do in the saved file. In separate checks, inserting on Month instead left both references at Results!C5, and a local link moved once on both sheets. This tests the address returned to VBA, not a click on the copied control.

Both interpreter and JIT requests gave the table above on clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, default host options, Guarded, only the synthetic project trusted. No Excel run. The [existing copy test](../../../crates/calc-host-vba/tests/opened_projects.rs#L6753-L6826) checks control identity, geometry and state without a prior insertion on a different sheet. The tracker covers modelling controls (dc-m2mm5) and checking saved files in Excel (dc-ruhws). I found no earlier report of this live address changing.

## Where to look

The [copy](../../../crates/calc-host/src/sheet_copy.rs#L499-L505) takes the current link. The [VBA reader](../../../crates/calc-host/src/automation/active_x.rs#L123-L128) asks for the [current link](../../../crates/calc-host/src/state.rs#L1126-L1138) again. The path for a saved address [applies edits starting at zero](../../../crates/calc-host/src/chart.rs#L1618-L1640). The likely explanation is that the copy already has C6 and the reader applies the insertion again. Check `ListFillRange`, column edits and deletions too.
