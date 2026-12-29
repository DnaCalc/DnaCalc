# Reopening a sheet changes a nonbreaking space in a button caption

**Open · 2026-12-29 · DNA Calc**

A macro copies `5 kg` from a cell to a Forms button. After saving and reopening the workbook the button no longer matches the cell. A comparison that identified this button by its caption now returns False. The same happens with a check box.

## Reproduce

1. In a new workbook set A1 to `"5" & ChrW(160) & "kg"`. Set a button's Caption to A1's Value2.
2. Read the second character with `AscW(Mid(..., 2, 1))`. Save as XLSX, close and reopen.
3. Read the second character in A1 and in the caption. Compare the full strings. Repeat with `ChrW(32)` as a control.

Run the [two cases](cases/caption-space.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh caption-space
```

Clean isolated DNA Calc master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, en-US, automatic calculation. The interpreter and JIT requests agreed.

| Separator | Caption before | A1 reopened | Caption reopened | Equal after reopen |
|---|---:|---:|---:|---|
| Ordinary space | 32 | 32 | 32 | True |
| Nonbreaking space | 160 | 160 | **32** | **False** |

**Expected:** 160 in both places and True. The program wrote the exact same UTF-8 bytes `35 c2 a0 6b 67` in `xl/sharedStrings.xml` and in the button's `font` text in `xl/drawings/vmlDrawing.vml`. That is the only drawing in this workbook. Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `caption.xlsx` for the command to inspect it. The last case leaves the nonbreaking example there.

The [writer](../../../crates/calc-doc/src/save/controls.rs#L408-L428) calls this HTML text. U+00A0 is content, outside [the ASCII whitespace that markup can collapse](https://infra.spec.whatwg.org/#ascii-whitespace). This case has one character between two words, no indent or line break. The expectation concerns DNA Calc reading its own file. No live Excel comparison.

## Where to look

The [reader](../../../crates/calc-doc/src/load/drawing.rs#L247-L257) takes the caption from the legacy drawing when no other shape provides it. [The textbox path](../../../crates/calc-doc/src/load/drawing.rs#L347-L362) calls [legacy_text](../../../crates/calc-doc/src/load/drawing.rs#L55-L68), which splits on Unicode whitespace and rejoins with ASCII spaces. Check other Forms captions using the same path and the existing [multiline test](../../../crates/calc-doc/tests/drawing_layer.rs#L1991-L2010). In separate trials both a narrow nonbreaking space and an ideographic space became 32. A hyphen remained 45. Ordinary markup indentation is excluded from this finding.
