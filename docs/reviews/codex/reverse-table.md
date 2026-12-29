# Growing a table drops the first amount from an imported sum

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` both imported sums followed 3, 7, 3, 7 through growth, Undo and Redo. Undo restored each original endpoint order.

## Original failure

Open a file with `Cost` in A1, amounts 1, 2 and 4 below it, and a table covering A1:A3. A sum in D1 reads the two data rows in reverse order. Extend the table to A4. D1 now gives **6 instead of 7**. The first row is still in the table but has silently left the sum.

## Reproduce

From the DnaCalc root on Linux, build the [host test](cases/reverse_table.rs). It makes the control workbook using DNA Calc. Reverse only the two endpoints in the worksheet XML. Both copies have the same cached value. The test requires freshly calculated results.

```sh
out=$(mktemp -d)
cargo build --locked --target-dir "$out" --config 'profile.dev.package."*".opt-level=0' -p workbook-cases
deps="$out/debug/deps"
rustc --edition 2024 -L "dependency=$deps" --extern calc_host=$(echo "$deps"/libcalc_host-*.rlib) \
  docs/reviews/codex/cases/reverse_table.rs -o "$out/resized"
cd "$out"
./resized create control.xlsx
python3 - <<'PY'
from zipfile import ZipFile
with ZipFile('control.xlsx') as src, ZipFile('reversed.xlsx','w') as dst:
    for name in src.namelist():
        data = src.read(name)
        if name == 'xl/worksheets/sheet1.xml':
            assert data.count(b'SUM(A2:A3)') == 1
            data = data.replace(b'SUM(A2:A3)', b'SUM(A3:A2)')
        dst.writestr(name, data)
PY
./resized control.xlsx
./resized reversed.xlsx
```

| D1 on open | After resize | Undo | Redo |
|---|---|---|---|
| SUM(A2:A3) = 3 | SUM(A2:A4) = 7 | 3 | 7 |
| SUM(A3:A2) = 3 | SUM(A3:A4) = 6 | 3 | 6 |

The last assertion fails. The host rule in `crates/calc-host/src/tables.rs:484–494` extends ranges that cover all data rows. Both have that property. Even if a reversed range were deliberately left alone it would still give 3. Neither interpretation gives 6. This test makes no claim about Excel's treatment of the edit.

## Why it escapes the checks

The workbook scenario runner normalizes the reversed endpoints when entering the formula. Both runs then give 7. **Opening** the file preserves the reversed spelling. The library alone also rewrites absolute and sheet-qualified reversed ranges incorrectly.

`crates/calc-engine/src/structural.rs:477–489,532–560` matches on the normalized rectangle (`crates/calc-value/src/grid.rs:107–119`) but replaces the last digits of the original text. Here the lower row is at the start. Check shrinking tables, array and column formulas, names, rules and charts too (`crates/calc-host/src/tables.rs:527–559`).

Reproduced twice on master `0737b20699c595f584802d11187cb98947da5ef9`. The clean build started at `44098621a`. Only the unrelated clock add-in and a workflow changed. Reviewed `9cc752a94` and the resizing path in `35f8927c6`. The last-digit replacement dates to `7d7cdb615`. No duplicate found in the two trackers, earlier reviews or recorded engine cases.
