# A text box shows an extra term in an equation

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` the rendered text was `1+2-▭3` and `1+2+▭3`. Both final runs kept just the boxed 3.

## Original failure

A workbook shows **1+2+2+▭3** where the author wrote **1+2+▭3**. Here ▭3 means a boxed 3. The repeated 2 appears in the markup sent to the page. This is a display error. No calculation or change to the saved workbook is claimed.

Checked on master `019419f5a03528b224611dc68861de1722c3e5fa` after a clean build at `44098621a`. The only intervening edit was to calc-clock-addin, outside the dependency tree of either build target. Reran the reduced test on the new tip. The reader changed in `fecebc435`.

## Reproduce from the repository root

Use a fresh target directory to select just one library of each name. The [writer](cases/two.py) reuses the project's own equation fixture generator. The [check](cases/two.rs) opens the workbook and extracts the text of the actual shape markup.

```sh
out=$(mktemp -d)
p=docs/reviews/codex/cases
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p calc-chart-render -p workbook-cases
deps="$out/debug/deps"
rustc --edition 2024 -L "dependency=$deps" \
  --extern calc_doc=$(echo "$deps"/libcalc_doc-*.rlib) \
  --extern calc_skin=$(echo "$deps"/libcalc_skin-*.rlib) \
  --extern calc_chart_render=$(echo "$deps"/libcalc_chart_render-*.rlib) \
  "$p/two.rs" -o "$out/two"
python3 "$p/two.py" "$out/minus.xlsx" -
python3 "$p/two.py" "$out/plus.xlsx" +
"$out/two" "$out/minus.xlsx"
"$out/two" "$out/plus.xlsx"
```

Only the sign **between** the equations changes. Minus gives `1+2-▭3` and passes. Plus gives `1+2+2+▭3` and the assertion fails. Both the structured math and the supplied plain text contain the 2 exactly once. A fraction with a plus in its numerator followed by a boxed expression also duplicated part of the fraction.

## Why

In `crates/calc-doc/src/load/drawing.rs:1114–1119,1126–1137`, `between_words` splits the fallback string at the first occurrence of the intervening text. It takes the **inner** plus, assigning `1` to the first equation and `2+▭3` to the second. The fallback still looks right when joined. But `crates/calc-chart-render/src/drawn.rs:211–223` supplies both the text and converted math. In `crates/calc-skin/src/drawn_shape.rs:1509–1520` the first equation uses its full MathML and the second needs the fallback because borderBox is unsupported. This mixes two different boundaries.

Also check other repeated separators and adjacent equations with only one convertible to MathML. The documented fallback for unsupported math is intentional. Repeating a term is not part of that design. Neither tracker nor the earlier reviews had a matching report.
