# Worksheet differences found by the function fuzzer

Each row links to a comparison repeated in a fresh Excel workbook. The commit identifies the DNA Calc build tested. The most serious differences come first.

| State | What goes wrong | Function | Commit |
|---|---|---|---|
| Open | [The first amount is 10 instead of 30](group-blank-first.md) when a descending table summary has a blank category | GROUPBY | `5af6e4300` |
| Open | [A report selects East instead of West](group-tied-amounts.md) when sales tie in a two-field table | GROUPBY | `5af6e4300` |
| Open | [A log shows 1 January instead of 2 January](xml-timestamp.md) when MAX skips an imported timestamp | FILTERXML | `7633283bf` |
| Open | [An order worth 10 drops out of a total of 30](xml-any-tag.md) when it has both A and B tags and the filter asks for a tag other than A | FILTERXML | `5af6e4300` |
| Open | [A report totals 20 instead of 30](xml-later-value.md) when only the second quantity exceeds the limit | FILTERXML | `5af6e4300` |
| Open | [A sum is 5 instead of 3](xml-numeric-filter.md) when an XML filter compares +2 or 2E1 with zero | FILTERXML | `5af6e4300` |
| Open | [A report adds identifiers and gets 46 instead of 120](xml-attributes.md) when each sale lists the amount first | FILTERXML | `5af6e4300` |
| Open | [A product listed in French appears as Book instead of Livre](xml-language.md) when a report falls back to the first name | FILTERXML | `7633283bf` |
| Open | [A formula check misses a total](formula-case.md) when SUM was entered in lower case and FIND looks for capitals | FORMULATEXT | `7633283bf` |
| Open | [A date in a report becomes 15 March 2023 instead of 2023-03-15](system-sections.md) when a later format section uses the system date or time | TEXT | `5af6e4300` |
| Open | [A total falls from 50 to zero](indirect-dots.md) when the range in a text cell uses two dots between addresses | INDIRECT | `1662237df` |
| Open | [An imported total is 8 instead of 5](xml-code-position.md) when a filter reads part of a code that starts with an emoji | FILTERXML | `5af6e4300` |
| Open | [A time code that Excel rejects lets a report show a value](short-time.md) even when the invalid section is unused | TEXT | `5af6e4300` |
| Open | [Two flags become one incomplete result](flag-pairs.md) when a formula splits adjacent country flags into columns | REGEXEXTRACT, REGEXTEST | `7633283bf` |
