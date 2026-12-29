# Retrying Restore drops the workbook that just came back

**Open · 2026-12-29 · DNA Calc**

Two workbooks have unsaved edits. Restore brings back the first and still offers the second. Choose Restore again when the second file is available and the first edit disappears. Only the second workbook's edit remains in the recovery journal. No one chose Discard, closed the first workbook or made a new edit.

## Reproduce

Run the [case](cases/recovery.sh) from the repository root with Bash, jq and Rust. The test uses the native shell's real workbook service, a single window that follows the active workbook, and the project's in-memory journal. It simulates one unavailable read of the copy of `Sales.xlsx`, not a malformed workbook or a crash.

```sh
bash docs/reviews/codex/cases/recovery.sh
```

1. Type `first` in Book1 A2. Open a blank `Sales.xlsx` and type `second` in A3. End the test session with both workbooks in the journal.
2. Start another session. Make only the saved copy of `Sales.xlsx` temporarily unavailable in the store. Choose Restore. Book1 shows `first`. The outcome says it restored 1 of 2 steps and the remaining offer names Sales.xlsx.
3. Put back the exact original copy of `Sales.xlsx` under its original key. Choose Restore again. Inspect both journal slots before the requested reload, then let the new session process the request. Read A2 and A3 in **every** open workbook.

| When the file copy is available | Current journal just before reload | Still offered | Contents after reload and recovery |
|---|---|---|---|
| On the first attempt | Both edits | Nothing | One workbook with `first` in A2, another with `second` in A3 |
| On the retry | Empty | Only the A3 edit | Only one workbook, with `second` in A3 |

Both should survive in either case. The test checks that the first workbook was still in the current journal after step 2. The test never writes either journal slot. It changes the availability of one file copy only. The [browser store](../../../apps/dna-calc-preview/src/recovery_store.rs#L172-L181) also returns no bytes when both reads fail. I did not reproduce a storage outage in a browser or on Windows.

## The two edits belong to the same recovery

The [multi-workbook test](../../../apps/dna-shell/tests/recovery.rs#L442-L516) requires all changed workbooks to come back. The [restart test](../../../apps/dna-shell/tests/recovery.rs#L267-L287) deliberately discards **newer** work done before choosing Restore. Here the only work in the new session is what Restore itself just recovered. The [single blocked file test](../../../apps/dna-shell/tests/recovery.rs#L518-L563) has no successful first workbook to lose.

`apps/dna-kit/src/recovery.rs:260–275` separates the restored steps from those that could not open and adopts the first set as current. `apps/dna-skin-runtime/src/journal.rs:252–254,370–375` counts those lines as work. On retry, `apps/dna-kit/src/recovery.rs:110–126` clears the current slot before restarting. The trace shows it empty **before** the next session starts. Check held drafts and a file that was already open in another window as well.

Verified on a clean isolated build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, default workbook settings, no random inputs. Reviewed `4bc8b50e6`. All 11 existing shell recovery tests passed. I found no prior report of the partial retry in the tracker or reviews, including dc-iqu0m and dc-o1yy3.
