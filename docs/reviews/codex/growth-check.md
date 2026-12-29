# The workbook fuzzer reports a correct table expansion as a broken reference

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · review tooling**

On clean master `8404e2875` the original `written` check completed both comparisons with none left out and no false alarm.

## Original failure

People checking a regression can be told to undo the very behavior the host is meant to provide. The `written` check requires a sum to omit the row just added to its table. The sum itself is correct.

## Reproduce

From the DnaCalc root on master `0737b20699c595f584802d11187cb98947da5ef9` with the [case](cases/growth.json) from this branch, run

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- check docs/reviews/codex/cases/growth.json --property written
```

It exits 1 with `S!D1 =SUM(A2:A2) became =SUM(A2:A3), not =SUM(A2:A2)`. Two comparisons, none left out. Expected no finding. The host expands Sales from A1:A2 to A1:A3 and the sum grows from 1 to 3. Its rule covers ranges spanning the full data column, including A2:A2. See `crates/calc-host/src/tables.rs:484–494,1741,2241–2272` and the explicit resize recording in `crates/calc-host/tests/fixtures/engine/other-tablereach-degenerate/excel.json`, step 1. That recording concerns explicit resize only.

## Controls and cause

- Remove the table or set A4 instead. The formula stays put and the check passes.
- Start with 2 in A3 and use `["table-resize","Sales","S!A1:A3"]`. The same formula change and answer result. The check makes only one comparison and reports no fault.
- Use `["type","S!A3","2"]`. The same false alarm returns.

In `f49318601`, `tools/workbook-cases/src/scenario.rs:1635–1638` routes set through EnterValues so a table can grow. But `tools/workbook-cases/src/fuzz/texts.rs:570–598` still models set and type as Change::Nothing outside the entered cells. The exception in `fuzz/properties.rs:1047–1052` covers the original table, leaving D1 outside it. Check formula entry and fill beside a table too. Keep checking unrelated references.

Replayed the reduced input with the clean native build. The two changes since its start at `44098621a` touch only a workflow and the separate clock add-in. Checked the trackers, known.tsv and earlier reviews. No matching exception found.
