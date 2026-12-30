# A macro approves 40 while its maximum stays at 17

**Open · 2026-12-30 · DNA Calc**

In Manual, changing the input to a capped limit makes `Validation.Value` return True until Calculate. A macro that pays only valid amounts saves **40 instead of 0**. The maximum is 17 before, during and after the edit. Typing 40 still fails.

## Reproduce with one formula

Run the [payment case](cases/pending-payment.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh pending-payment
```

1. Put 40 in A1, 25 in D1 and `=MIN(D1,17)` in B1. Give A1 a Whole Number Stop rule, less than or equal to `=$B$1`. Rebuild and switch to Manual.
2. Change D1 to 26. Start C1 at 0. If `Range("A1").Validation.Value` returns True, copy the amount from A1 to C1.
3. Calculate, save an XLSM copy and read C1 on reopening.

| When | B1 | Validation.Value | Host audit of A1 |
|---|---:|---|---|
| Before the edit | 17 | False | Invalid |
| After the edit | 17 | **True** | Unavailable |
| After Calculate | 17 | False | Invalid |

**Expected:** False throughout, leaving C1 at 0. [Microsoft defines True](https://learn.microsoft.com/en-us/office/vba/api/excel.validation.value) to mean that the cell meets its criteria. Neither the displayed nor the recalculated limit can admit 40. If DNA Calc cannot decide, it should say so, as its [audit test](../../../crates/calc-host/tests/round_trip.rs#L22084-L22132) requires. I did not run Excel or assume which limit it would use if they differed.

Both VBA engines gave `17:False/17:True/17:False/40` on clean isolated master `402f727bf3cd8419baee6bbd8316ecd7170689eb`, Linux x86-64, Rust 1.94.1, en-US, synthetic inputs, no seed. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `payment.xlsm` for the command. In `xl/worksheets/sheet1.xml`, A1 and C1 hold 40, B1 holds `MIN(D1,17)` with 17, D1 holds 26 and the Stop rule still names `$B$1`.

## What distinguishes the false approval

Replaying the edit in the host with one and four workers, the audit reported “A validation bound has no current value” and counted zero valid, one unavailable. Typing 14 succeeded, 40 and 41 failed. In Automatic, the audit marked 40 invalid and entry decisions stayed the same. This differs from [typing after reopening](manual-list.md), where the entry itself succeeds.

In 48 further trials per engine all eight with a pending amount or limit gave the false approval. Tested Whole Number, Decimal, Custom and List. For the pending amount, A1 was `=MAX(D1,40)` and B1 was a constant 17. All 40 controls per engine agreed: Automatic, Calculate before the check, or only an unrelated formula waiting.

No copy or link is necessary. A similar approval in [copied rules](group-limit.md) followed an incorrect address. With no copying, 32 linked cases per engine also saved 40 against 19 despite the worksheet's False. Both `LivePrice` pointing straight to the other workbook and `LivePrice` pointing to a local cell linked to it showed the effect. With both files open the host reported the custom rule and numeric bound unavailable, even though the worksheet tracked 17, 40 and 19. These are further examples, not separate counts.

**Hypothesis:** the [macro reader](../../../crates/calc-host/src/automation/range_rules.rs#L88-L98) treats anything except `Invalid` as valid. This includes `Unavailable` for a [pending amount](../../../crates/calc-host/src/validation.rs#L1009-L1019) or [pending limit](../../../crates/calc-host/src/validation.rs#L1074-L1088). Check cached subjects too. I found no matching report in either tracker or the reviews. The entry comparison in dc-agj9n and the audit in dc-971p.40 are separate operations.
