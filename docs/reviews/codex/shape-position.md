# A text box changes 25 kg to 227kg instead of 27 kg

**Open · 2026-12-29 · DNA Calc**

A macro updates the quantity in a label. It uses the position and length supplied by the label itself. The edit starts one character late, so it leaves the initial 2 and takes away the space before the unit. The wrong amount survives saving and reopening.

## Reproduce

Run the [two cases](cases/shape-position.txt) from DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh shape-position
```

1. In a text box put `📈 `, using `ChrW` twice so the VBA source itself stays ASCII. Append `25` with `TextRange2.InsertAfter`, keeping the returned range `part`. Append ` kg`.
2. Read and replace `part` with `27`. In a separate identical workbook do the same through `t.Characters(part.Start, part.Length)` on the full text `t`.
3. Save an XLSM copy and read its text box again.

| Range used | Selected text | After replacement | Reopened |
|---|---|---|---|
| Returned range | `25` | 📈 27 kg | 📈 27 kg |
| Its own start and length | `5` and a space | **📈 227kg** | **📈 227kg** |

Both interpreter and JIT requests gave those results on clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, en-US, ordinary in-memory macro workbook. `xl/drawings/dnaDrawing.xml` contains `📈 227kg`. With `X` in place of the pictogram both routes selected `25` and saved `X 27 kg`.

**Expected:** the same range should select `25` both ways. Microsoft describes [Start](https://learn.microsoft.com/en-us/office/vba/api/office.textrange2.start), [Length](https://learn.microsoft.com/en-us/office/vba/api/office.textrange2.length) and the corresponding [Characters arguments](https://learn.microsoft.com/en-us/office/vba/api/office.textrange2.characters). The [recorded insertions](../../../crates/calc-host-vba/tests/fixtures/shape-text/excel.tsv#L166-L169) exercise ordinary letters. This case needs no decision about how Excel counts the pictogram. Whichever unit is used, the reader and writer should agree. No live Excel run.

## Where to look

`part.Start` was 4 and `part.Length` was 2. [Start and Length](../../../crates/calc-host/src/automation/shape_text.rs#L488-L494) [count UTF-16 units](../../../crates/calc-host/src/automation/shape_text.rs#L225-L229), two for 📈. [Characters](../../../crates/calc-host/src/automation/shape_text.rs#L408-L437) instead [takes one position per stored letter](../../../crates/calc-host/src/automation/shape_text.rs#L684-L690), one for 📈. That makes position 4 the second digit. Check selection via `Item`, text formatting and ranges containing a pictogram as well. The existing shape text comparisons passed. I found no matching report under dc-3zb90 or in earlier reviews. The worksheet function LEN's compatibility setting is a separate matter.
