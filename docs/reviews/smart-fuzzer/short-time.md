# TEXT accepts a leading A/P in a section Excel rejects

A time template starts a section with `A/P`. In the tested region Excel reports a format error even on rows that use another section. DNA Calc can return the input as text, so a check with IFERROR would miss the problem.

| Formula | Excel | DNA Calc |
|---|---|---|
| `=TEXT("x","A/P")` | `#VALUE!` | `x` |
| `=TEXT(TRUE,"A/P")` | `#VALUE!` | `TRUE` as text |
| `=TEXT(1,"0;A/P")` | `#VALUE!` | `1` as text |
| `=TEXT(1,"[$-409]A/P h")` | `#VALUE!` | `A/P 0` |
| `=TEXT(1,"A/P")` | `#VALUE!` | Refused as not modelled |

Both reject `A/P h` for 1 without the language tag. Both accept `0;AM/PM` for 1 and `AM/PM` for the text `open`. The fuzzer also found the leading `A/P` after a colour or a language tag.

Repeated on 30 December 2026 in separate workbooks with no input cells. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`.

In `crates/calc-func/src/format/mod.rs`, the check for a leading `A/P` is inside `render_code` for the selected date section and depends on `locale_declared`. The `text_of_text` path uses the compiled format without that check.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/short-time.txt` with [these questions](short-time.txt).
