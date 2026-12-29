# Changing a form caption can change what its untouched VBA code says on reopen

**Open · CalcForms · 2026-12-29**

A standalone form has the caption `Café` and a VBA message containing `Ø±0.1 mm`. Changing only the caption to `Cafe` and reopening the form makes CalcForms read a different message. The VBA bytes on disk have stayed identical. An editor or host that consumes the decoded text sees a changed string.

Reproduced with a clean Linux build of CalcForms master `3c6bba2c0842f4dff6744259a3720f3b884a6fc8`, also the version in DNA Calc `3665567fc`. The report and [test](cases/form_caption.rs) are in DNA Calc. The test creates a blank form in memory using CalcForms' own writer. It never runs the VBA.

## Reproduce

From DNA Calc with a sibling CalcForms checkout at that revision, run

```sh
d=$(mktemp -d)
cargo build --locked --manifest-path ../CalcForms/Cargo.toml --target-dir "$d" -p calcforms-formfile
rustc --edition=2021 docs/reviews/codex/cases/form_caption.rs \
    -L dependency="$d/debug/deps" \
    --extern calcforms_formfile="$d/debug/libcalcforms_formfile.rlib" -o "$d/probe"
"$d/probe"
```

Actual output

```text
Before  MsgBox "Ø±0.1 mm"
After   MsgBox "ر0.1 mm"
```

Expect both lines to contain `Ø±0.1 mm`. The test verifies the first round trip, identical FRX, and exactly one changed byte in the entire FRM. [W012, lines 108–110 and 302–304](https://github.com/DnaCalc/CalcForms/blob/3c6bba2c0842f4dff6744259a3720f3b884a6fc8/docs/worksets/W012_forms_designer.md#L108-L110) calls for preserving the encoding and code. The smaller caption-only case also fails. Set a blank form's caption to `Ø±0.1 mm` alone, encode and reopen with `project = false`. It reads `ر0.1 mm`. Adding a trailing `é` makes it work. An explicit UTF-8 project also round-trips.

## Likely cause

In CalcForms `crates/calcforms-formfile/src/header.rs:21–25`, the reader treats any standalone non-ASCII byte sequence that is valid UTF-8 as UTF-8. The writer at lines 147–157 uses Windows-1252 for this file. In that encoding `Ø±` is `D8 B1`, also valid UTF-8 for U+0631. A lone `E9` in the caption originally ruled out UTF-8. Removing the accent changes how the entire module is decoded.

Automatic detection is inherently ambiguous and the heuristic may be deliberate. Here the writer knows the original encoding. In `crates/calcforms-designer-cli/src/files.rs:120–128` the save check reopens the bytes but only checks for a parse error. The byte-equality check in `crates/calcforms-formfile/tests/roundtrip.rs:5–10` also passes even with the wrong decoded text. Check other standalone loads of captions, tags and control event code for the same issue. No matching tracker or previous review entry found.
