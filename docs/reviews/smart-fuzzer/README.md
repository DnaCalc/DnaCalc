# Worksheet differences found by the function fuzzer

Each row links to a comparison repeated in a fresh Excel workbook. The commit identifies the DNA Calc build tested. Open differences come first, in order of severity.

On 1 January 2027 all 87 questions rechecked for the 14 repaired reports agreed on `782a3f6b5` with Excel for Windows 16.0.20729.20116, en-ZA. The extra XML attribute control using `//@*` was left out after an earlier timeout.

After `6d0093030`, all 21 questions for TEXTJOIN, TEXTSPLIT and PROB agreed on `69c9f7cb8` with fresh answers from the same Excel build and region on 1 January. The earlier build disagreed on 13 of them.

| State | What goes wrong | Function | Commit |
|---|---|---|---|
| Open | [Two sales count for 40 instead of zero](two-fields-one-flag.md) when a two-field summary uses one filter cell | GROUPBY | `590d9a79f` |
| Open | [A total doubles from 20 to 40](options-from-cells.md) when two cells supply the options | TRIMRANGE, GROUPBY | `782a3f6b5` |
| Open | [A forecast check gives #VALUE! instead of zero](earlier-error.md) when a blank hides an earlier #N/A | SUMXMY2, CORREL, PEARSON, SLOPE, PROB | `69c9f7cb8` |
| Open | [A report shows East twice](group-filter-options.md) when two total settings share a filter | GROUPBY | `590d9a79f` |
| Repaired | [A sale worth 12 drops out of a total](join-missing-flag.md) when the argument for ignoring empty cells is left out | TEXTJOIN | `782a3f6b5` |
| Repaired | [A report hides an invalid delimiter list](split-first-error.md) when a blank comes before an unavailable value | TEXTSPLIT | `782a3f6b5` |
| Repaired | [A check reports an empty column](prob-gaps.md) when the probabilities are one row too low | PROB | `782a3f6b5` |
| Repaired | [The first amount is 10 instead of 30](group-blank-first.md) when a descending table summary has a blank category | GROUPBY | `5af6e4300` |
| Repaired | [A report selects East instead of West](group-tied-amounts.md) when sales tie in a two-field table | GROUPBY | `5af6e4300` |
| Repaired | [A log shows 1 January instead of 2 January](xml-timestamp.md) when MAX skips an imported timestamp | FILTERXML | `7633283bf` |
| Repaired | [An order worth 10 drops out of a total of 30](xml-any-tag.md) when it has both A and B tags and the filter asks for a tag other than A | FILTERXML | `5af6e4300` |
| Repaired | [A report totals 20 instead of 30](xml-later-value.md) when only the second quantity exceeds the limit | FILTERXML | `5af6e4300` |
| Repaired | [A sum is 5 instead of 3](xml-numeric-filter.md) when an XML filter compares +2 or 2E1 with zero | FILTERXML | `5af6e4300` |
| Repaired | [A report adds identifiers and gets 46 instead of 120](xml-attributes.md) when each sale lists the amount first | FILTERXML | `5af6e4300` |
| Repaired | [A product listed in French appears as Book instead of Livre](xml-language.md) when a report falls back to the first name | FILTERXML | `7633283bf` |
| Repaired | [A formula check misses a total](formula-case.md) when SUM was entered in lower case and FIND looks for capitals | FORMULATEXT | `7633283bf` |
| Repaired | [A date in a report becomes 15 March 2023 instead of 2023-03-15](system-sections.md) when a later format section uses the system date or time | TEXT | `5af6e4300` |
| Repaired | [A total falls from 50 to zero](indirect-dots.md) when the range in a text cell uses two dots between addresses | INDIRECT | `1662237df` |
| Repaired | [An imported total is 8 instead of 5](xml-code-position.md) when a filter reads part of a code that starts with an emoji | FILTERXML | `5af6e4300` |
| Repaired | [A time code that Excel rejects lets a report show a value](short-time.md) even when the invalid section is unused | TEXT | `5af6e4300` |
| Repaired | [Two flags become one incomplete result](flag-pairs.md) when a formula splits adjacent country flags into columns | REGEXEXTRACT, REGEXTEST | `7633283bf` |
