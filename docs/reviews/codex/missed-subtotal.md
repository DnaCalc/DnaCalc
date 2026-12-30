# A subscriber still calls an out-of-date subtotal calculated

**Open · 2026-12-30 · DNA Calc**

In Manual mode, a client following a subtotal can mistake **8 for a current amount**. A fresh read flags the 8 as stale. Calculate gives **0**. The old number is allowed to stay until Calculate. The missing warning is the fault.

## Hide the same row twice

1. Start in automatic mode. Put `Amount`, 2 and 4 in A1:A3, 8 in D4 and `=SUBTOTAL(9,D4)` in F1. Hide row 4.
2. Filter A1:A3 to show only 2. The filter ends above row 4. F1 still reads 8.
3. Switch to Manual. Subscribe to F1 and apply each update to a `DeltaMirror`. Compare it with a fresh projection of F1 from the same session.
4. Hide row 4 again. Read both ways before pressing Calculate, then calculate and read again. For the control omit the first Hide in step 1.

| After step 4 | Updates on Hide | Fresh read | Subscriber | Both after Calculate |
|---|---:|---|---|---|
| First Hide | 1 | 8, stale | 8, stale | 0, calculated |
| Second Hide | **0** | 8, stale | **8, calculated** | 0, calculated |

The [session contract](../../../crates/calc-host/src/session.rs#L11-L21) promises that a subscriber gets changes in provenance as well as value, exactly as a fresh read would. The [workbook checker](../../../docs/design/workbook-fuzzer.md#L44) tests the same rule. A listener cannot distinguish the second Hide from a still-current 8. This is a client API result. I did not establish what a particular desktop view draws.

## Reproduce

```sh
bash docs/reviews/codex/cases/entry.sh missed_subtotal
```

The [case](cases/entry.rs#L1342) checks both starting values, both final zeros and agreement before calculation. It fails only for `repeated=true` on clean isolated master `ddf86ae385996a191b709da1f90e6f698a272989`, Linux x86-64, Rust 1.94.1, default blank workbook, no random inputs.

In separate checks with one and four workers, both a sheet subscription and a window missed the update. `=F1*3` stayed marked calculated at 24 until it became 0. Reapply also missed both updates with `=SUBTOTAL(9,D4)+0*H2` in F1 and a zero entered in H8 after filtering. First Hide, Show and automatic calculation agreed. With `=D4` and no filter the stale flag still differed on a second Hide, even though the amount stayed 8 after Calculate.

## Where to look

The [recorded repeated Hide](../../../crates/calc-host/tests/fixtures/engine/ms-filterscope-repeat/scenario.json) suggested the example. Its automatic calculation question is separate. The checker first flagged [repeated Hide](../../../crates/calc-host/tests/fixtures/engine/ms-rankcut-manualhide/scenario.json) and [Reapply](../../../crates/calc-host/tests/fixtures/engine/ms-rankcut-manualfilter/scenario.json) on fixed arrays. Neither an array nor AGGREGATE is needed here.

**Hypothesis:** [the engine marks readers pending](../../../crates/calc-engine/src/edit.rs#L1004-L1026) even when the row or filter setting is unchanged. The [empty edit path](../../../crates/calc-host/src/session.rs#L2520-L2534) calls [calculate_again](../../../crates/calc-host/src/session.rs#L5041-L5046), which skips Manual. Check whether that path needs to publish pending cells even without an authored edit. I found no equivalent subscription report in the two trackers or reviews.
