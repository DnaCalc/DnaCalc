# Selecting another reference replaces the wrong amount

**Open · 2026-12-29 · DNA Calc Classic**

In Function Arguments, replacing two highlighted references in one visit gives **42 instead of 48**. Doing the same edits in two visits gives 48. In a chart this can replace sales with week numbers and turn a fall into a rise.

## Four amounts and one sum

1. Enter 2, 5, 40 and 8 across A1:D1. In A3 enter `=SUM(A1+B1)`. It gives 7.
2. Select A3, press Shift+F3, click the first argument and press F2. Highlight `B1` and click D1. The box now says `A1+D1`.
3. Without closing the box, press Home and Shift+Right twice. Check that `A1` is highlighted. Click C1 and accept.

| How the second edit is made | Formula accepted | A3 |
|---|---|---:|
| Type both replacements | `=SUM(C1+D1)` | 48 |
| Accept the first pick, reopen and replace A1 | `=SUM(C1+D1)` | 48 |
| Leave the caret after D1 and point again | `=SUM(A1+C1)` | 42 |
| **Highlight A1** and point again in the same box | `=SUM(A1+C1)` | **42** |

The third row is intentional. The fourth should replace the highlighted `A1` and leave `D1` alone. Undo gave 7 and Redo gave 42. The [case](cases/argument-picks.sh) checks the actual highlighted text, the accepted formula and the cell, rather than the preview alone.

## A chart uses the same selection logic

The [chart case](cases/chart-picks.sh) plots Jan and Feb against sales 4 and 8. In the SERIES formula highlight the values in B2:B3 and drag over D2:D3 (new sales 9 and 3). Then highlight the categories in A2:A3 and drag over C2:C3 (weeks 11 and 12). Include the sheet name in both highlights. Press Enter.

Typing the same replacements gives **9 then 3** for weeks 11 and 12. Pointing leaves the categories in A and puts **11 then 12** in the values argument. The bars rise instead of falling. The script compares the committed SERIES formula and both rendered bar heights, including after Undo and Redo.

## Run on a clean build

From the repository root with Rust, the wasm32 target and wasm-bindgen 0.2.117, build the page. Serve `target/page` over HTTP, then run the two cases separately with the page URL as the first argument.

```sh
DNACALC_WEB_PROFILE=dev CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RAYON_NUM_THREADS=1 \
  CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS='-C opt-level=s -C strip=debuginfo' \
  cargo xtask app bundle classic-preview --out target/page
bash docs/reviews/codex/cases/argument-picks.sh "$url"
bash docs/reviews/codex/cases/chart-picks.sh "$url"
```

Both fail the final comparison on isolated clean master `0354694cb47f90a30077b521e7c3ef08512fc721`. Linux x86-64, agent-browser 0.38.1, Chromium, 1500 × 880 at 2×, fresh blank books and default calculation. No random inputs or Excel run.

## Where to look

Classic says to use [the selected text](../../../apps/dna-kit/src/range_pick.rs#L320-L353) and [the argument caret](../../../apps/dna-kit/src/dialog/model.rs#L149-L154). The [existing test](../../../apps/dna-kit/src/range_pick.rs#L691-L706) deliberately repeats a pick at the same caret. The [chart test](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L28390-L28404) types between picks. Neither changes only the highlight. No earlier report found under dc-p1ef1.18, dc-zjsg.6 or in the reviews.

**Hypothesis:** [both editors](../../../apps/dna-kit/src/range_pick.rs#L400-L411) reuse [the last replacement boundaries](../../../apps/dna-kit/src/range_pick.rs#L116-L148) when the field and text match, before checking the new selection. Check formulas in validation and conditional formatting too.
