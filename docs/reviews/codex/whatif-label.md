# An error in the first label hides a good What-if range

**Open · 2026-12-29 · DNA Calc**

If the first input's label becomes `#N/A`, the What-if reader gives *How sure?* no ranges and no warning. Cost still has its name, its link to H2 and all three numbers. Moving Cost above the error keeps it in the results. The worksheet loses no data.

## Reproduce

Run the [case](cases/whatif.sh) from the repository root with Bash, jq and Rust. It reads through the native shell's workbook service and the view's own `ranges::follow`. It also asks the service for the same array independently. I did not test browser rendering.

```sh
bash docs/reviews/codex/cases/whatif.sh
```

Put 4 in H1 and 18 in H2. Make A1:E3 a table named `Uncertainty`:

| Input | Now | Low | Most likely | High |
|---|---|---:|---:|---:|
| Rate | `=H1` | 3 | 4 | 5 |
| Cost | `=H2` | 16 | 18 | 23 |

Change Rate to `="Rate"`, then `=NA()`, then back to Rate. Repeat with the two data rows in the opposite order, keeping the same references.

| Label in place of Rate | Rate first: usable inputs | Cost first: usable inputs |
|---|---|---|
| `="Rate"` | Rate, Cost | Cost, Rate |
| `=NA()` | None | Cost, #N/A |
| Rate | Rate, Cost | Cost, Rate |

All six readings have an empty fault list. In the failing one the host returned `{#N/A,"=H1",3,4,5;"Cost","=H2",16,18,23}`. The test requires only that **Cost still refers to H2 with 16, 18 and 23**, regardless of how the bad label itself should be handled. A separate `=1/0` gave the same omission. An error in any of the other four columns of the first row left Cost usable with one fault.

## Why the rows are independent

The [design](../../design/front-end/WHAT_IF.md#7-how-sure-ranges-and-runs) gives each input its own range. The [existing test](../../../apps/dna-view-whatif/src/ranges.rs#L272-L281) keeps usable rows among faulty ones. It starts with separate strings, after the step that loses Cost.

`apps/dna-view-whatif/src/ranges.rs:57–110` reads the five columns together. `apps/dna-kit/src/array_text.rs:8–15` strips the braces before testing for a leading `#`, so an array starting with an error takes the empty-result path for a single error. With no sound inputs, `apps/dna-view-whatif/src/sure.rs:139–148` requests no draws. `table.rs:293–319` gets neither rows nor a fault to show. Check the Board's group counts too: `apps/dna-view-board/src/model.rs:422–423` uses the same reader.

Verified on an isolated clean build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1` on Linux x86-64, Rust 1.94.1, default workbook settings, no random inputs. Reviewed `b61a65dda`. No prior report or matching engine fixture found. All 18 existing What-if view tests and six host uncertainty tests passed.
