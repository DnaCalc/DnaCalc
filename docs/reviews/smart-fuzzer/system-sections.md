# TEXT changes the date written by a conditional format

A report uses a time for values below one and a date for the rest. An export that expects a year, month and day in that order gets the month's name in the middle. These are the actual strings a later formula or an export reads.

| Formula | Excel | DNA Calc |
|---|---|---|
| `=TEXT(45000,"[<1]h:mm;[$-F800]yyyy-mm-dd")` | `2023-03-15` | `15 March 2023` |
| `=TEXT(0.5,"[>=1]yyyy-mm-dd;[$-F400]h:mm")` | `12:00` | `12:00:00` |
| `=TEXT(0,"0;;[$-F400]""off""")` | `off` | `00:00:00` |
| `=TEXT(-1,";[$-F400]")` | Empty text | `#VALUE!` |

The last formula needs only two sections and a time tag. With both tags in `=TEXT(0.5,"[>=1][$-F800]yyyy-mm-dd;[$-F400]h:mm")`, Excel writes `0 January 1900` and DNA Calc writes `12:00:00`. For 45000 both write `15 March 2023`. Removing the tag from the first example gives `2023-03-15` in both.

Repeated on 30 December 2026 in separate workbooks with no input cells. Excel for Windows 16.0.20729.20116, en-ZA. DNA Calc `5af6e4300`. The first lead came from a fuzzer case with three tagged sections.

In `crates/calc-func/src/format/code.rs`, `locale_tag` records the system pattern on each section. In `format/mod.rs`, `render_code` uses that pattern from the section chosen for the value. In these examples Excel's result also depends on the first section's tag.

Run `cargo xtask cells ask docs/reviews/smart-fuzzer/system-sections.txt` with [these questions](system-sections.txt).
