# Keeping our results clean

This page is the one place that says what happens when DNA Calc and Excel give different answers: how a difference is
found, checked again, repaired or explained, and how the outcome reaches every page that shows it. It runs for good
(owner, 27 December 2026: "so that we don't end up with lingering discrepancies"). `cargo xtask differences status` prints
where it stands.

## The two files

| File | Who writes it | What it holds |
|---|---|---|
| `crates/calc-func/differences.tsv` | the nightly build | Every case that differs today, one line each, with its cause |
| `crates/calc-func/difference-causes.json` | whoever looks into a difference | Every cause: the cases it explains, the decision, the bead that holds the work, and the sentence readers see |

A case without a cause is *new*. Everything else follows from these two files; there is no other list to keep.

## The routine

1. **Find.** Every night after the build, dna-koderbot compares master, whatever the tests said, with every answer we have kept from Excel: the
   function bank, the workbooks and the cell cases. That includes everything the fuzzers, the sweep and people's
   reports found, because each of those keeps Excel's answer. It writes `differences.tsv`.
2. **Doubt the test first.** Before our code is blamed, look at how the answer was recorded: was the whole result
   read, was it a blank cell, which region and settings, did an earlier calculation leave something behind, does the
   same formula give the same answer alone in a quiet Excel? When in doubt the decision is `ask`: the question goes to
   Excel again in the next batch (`cells ask`). If the recording was wrong, a cell case gets the decision `recording`,
   and an answer of the function bank moves to `held-observations/` in CalcFunc-Evidence, both with the reason and the
   later answer. Nothing is deleted.
3. **Decide.** Give the case a cause, with one of six decisions:

   | Decision | Meaning | What must be there |
   |---|---|---|
   | `repair` | Our code is wrong | an open bead |
   | `ask` | We can't tell yet, or the recorded answer is in doubt | an open bead |
   | `version` | Excel's versions differ, and we follow the version that is set. Formula sets and workbooks are compared as the version they were recorded with, so this is left for the function bank | a line in `excel_version.rs` ([excel-versions.md](../design/excel-versions.md)) |
   | `varies` | Excel's answer follows something outside the formula, such as what it calculated before | the evidence, in `why` |
   | `recording` | The recorded answer is at fault: asked again, Excel gives ours. No page shows it | the later answer, in `why` |
   | `documented` | Understood, and left as it is | the reason, in `why` |

   `match` says which cases the cause explains, as narrowly as it can, and `cases` how many there were when it was decided.
   When there are more, the cause is listed again, so that a pattern never hides a new fault. On its first day, a
   pattern for all of FORECAST.ETS.STAT nearly put a wrong answer to an ordinary question among the accepted ones.

   A difference in everyday use is a P1 bead and is repaired first. `documented` is for what no workbook can need; it is not
   a place to put work we don't feel like doing.
4. **Repair or explain.** A repair needs Excel's own answers to go by, never a guess. After the repair the next night's
   comparison drops the cases, and the cause shows up as "no case shows it any more": take it out and close its bead.
5. **Publish.** Nothing to do by hand, see below.

## What runs when

| When | What | Where |
|---|---|---|
| Every night, last step of `cargo xtask nightly` | The comparison, and the push of `witness-status.tsv`, `class-status.tsv`, `witness-differences.tsv`, `differences.tsv` and the workbook count in `RELEASES.md` | dna-koderbot |
| 05:17 | The Handbook takes the night's figures (`tools/efh-calcfunc/refresh.sh` there) and is published | dna-koderbot |
| Every morning | The loose-ends run lists new differences, causes whose bead is closed, causes nothing shows any more, and figures that are too old | `tools/housekeeping/housekeeping.py` |
| Every morning, after that | A Claude thread takes what is new through steps 2 to 4 and passes repairs and questions on. It writes to the owner only when a choice is the owner's | the project thread "Keep function results clean long-term" |
| When Excel is updated | The fixed questions are asked again; an answer that changed becomes `version` | the Excel PC |

The same can be run by hand: `cargo xtask differences measure FOLDER`, with CalcFunc-Evidence beside this clone, on any machine
(Excel's answers come from an AMD one; on an Intel one, such as dna-koderbot, it is built with `calc-func/x87-amd` by itself).

## Where results are shown

| Place | How it stays right |
|---|---|
| [Handbook](https://handbook.dnacalc.com/implementation/index.html): each function's label, counts and known differences | The nightly figures, each morning |
| [dnacalc.com/status](https://dnacalc.com/status/) | Built from the same files at each nightly publish, so one night behind |
| `docs/fun/function-bank-data.js`, the Function Bank | Weekly, `docs/fun/tools/refresh_function_bank.py`; the loose-ends run says when it is old |
| `crates/calc-func/fuzz-status.tsv` | `cargo xtask fuzz smart keep`; the loose-ends run says when it is old |
| Excel's crashes and hangs | `excel-hangs.json` and the Handbook's page made from it; those have no answer to compare, so they are not differences |
| Guides, articles and release texts | No totals: they link to the status page. An article with a date keeps the figures of its date |

A page that shows a result and is not in this table is a fault: add it here, or make it read from one of these.
