## 30 December 2026, round 4
- In visits 559–583 the engine asked 7,751 questions in 1,351 Excel seconds and settled 39,180 behaviours. Three SEQUENCE refusals had no Excel answer. No new cause was confirmed.
- Financial functions used 370 seconds for 7,773 gains, conditional functions 232 for 1,238 and lambda helpers 99 for 12,767. A first visit can settle many at once.
- The 1,158 targeted comparisons included repeats. GROUPBY gave two new causes in 159 questions and FILTERXML five in 181. Two more came from older TEXT leads from `ordinary` and `related`.
- Earlier probes saved no timings. Arm weights fade and mix local and Excel work. New visits count questions, attempts and gains by generator, splitting each sheet's time evenly.
- Single calls miss edits and re-entry (dc-v3ikr.60 and the independent XLOOKUP case), legacy arrays of references (dc-xiigx) and blanks inside IFNA before `7b845bb04`.
- We took the idea of tracing inputs to their uses from [AutoTest](https://doi.org/10.1109/VLHCC.2006.11). The new `branch` generator reproduced the known FREQUENCY problem ms-histedit twice in Excel.
- Replacing blanks in multi-cell ranges by zeros changed 319 answers before and 534 after in 2,448 local questions per build (17 functions, first 48 each for seeds 1291, 1433 and 1511).
- We dropped positive values for MAX and made TOROW and TOCOL ignore blanks. The latter change alone raised sensitivity from 180 to 206 of 960. Stop when fresh seeds show no gain.
- Checking both spill dimensions cut oversized local results from 32 to zero and raised readable spills from 1,801 to 1,912 in 2,400 TOROW, TOCOL, HSTACK and VSTACK questions.

## 1–2 January 2027, round 9
- In visits 634–1329 the engine logged 223,258 questions (51 unread) in 36,445 Excel seconds, settled 1,266,662 behaviours and wrote 98 records. Six causes led to reports here.
- In order of questions, Excel seconds, gains and reports, `related` had 10,908 / 2,939 / 666,645 / 2 and `ordinary` 116,361 / 16,643 / 19,601 / 0. The other four came from `block`, `pair`, `change` and a kept answer.
- By family the same counts were 55,164 / 10,012 / 335,838 / 2 for statistics, 32,654 / 5,456 / 217,715 / 2 for text and 17,814 / 2,938 / 93,523 / 2 for lookup and references.
- Of 874 answers in rounds 5–7, independent probes had 546 in 214 seconds including waits, 19 unanswered and two new causes, both in lookup and reference. We counted 148 new combinations of function, result shape and kinds, separate from code coverage.
- Single calls miss the reviewer’s named OFFSET (`f580643eb`) and legacy reference arrays (dc-xiigx). Replaying two builds caught the TEXTJOIN, TEXTSPLIT and PROB changes but missed the ranking repair in 3,434 questions.
- We tried [building around a selected row](https://arxiv.org/abs/2001.04174) at interior ranks. Mixing ordinary numbers, very large values, the finite maximum and the gap below it beat fixing the surrounding values, 46 versus 20 changes between a number and #NUM! in 1,728 questions each.
- Replacing four of every 96 questions across nine functions distinguished `590d9a79f` and `69c9f7cb8` 87 times versus zero in 3,456 fresh questions. We dropped ranges of ranks for AGGREGATE. A single middle rank exposed nine changes versus one in 384 questions.
- With the new `rank-scales` generator, the first 96 per function and seed exposed 30 changes between a number and #NUM! across nine functions versus zero in 3,840 questions each. Excel agreed with the repaired build on the first change for each of the nine. Numeric first cells rose from 2,741 to 2,757. Longer AGGREGATE calls had five entry refusals, up from three.
- After `78360eb7a`, one filter flag stopped the two-field GROUPBY test before the sort. A flag per sale raised visible ties between regions from 3 to 25 in 576 selected questions, with gains in both sort directions.

## 2 January 2027, round 12
- Engine visits 1330–1411 asked 20,674 questions in 4,178 Excel seconds and settled 95,265 behaviours. Four records gave one new cause in GROUPBY labels.
- In questions, Excel seconds and gains, `ordinary` had 10,061 / 1,657 / 177 and found that cause. `related` had 1,755 / 316 / 66,629 and `change` 1,373 / 243 / 11,308. The weights in `arms.tsv` also favoured `related`.
- Statistics had 5,171 / 1,379 / 40,644, finance 5,318 / 1,099 / 6,188, text 3,605 / 574 / 29,037 and lookup and reference 1,886 / 325 / 1,963.
- In rounds 9–11, 543 targeted answers took 219 seconds including waits. The 340 independent probes took 150 seconds and gave 89 combinations of function, result shape and kinds. FORMULATEXT and REGEXEXTRACT each gave one new cause.
- The reviewer’s COUNT through a name and the ERROR.TYPE repair in `ecff5dcc92` need a span of sheets. The stale LEN after a change of error source needs an edit.
- We tried [changing one expression](https://www.usenix.org/conference/osdi24/presentation/jiang) around a blank (dc-ymjf.2.101) with an error in the other cell. In 2,496 pilot questions, using an error in one eighth of branch draws with longer series cost 15 numeric answers against 94 at one quarter.
- On four fresh seeds across 13 functions, #VALUE! replaced an earlier error in 91 of 4,992 questions versus two before. Numeric answers fell from 3,529 to 3,505. Excel twice kept the [earlier error](earlier-error.md) for 12 functions. FREQUENCY and all direct controls agreed.
- ISBLANK exposed the [SWITCH default](switch-default.md) seven times in 768 IFS and SWITCH questions versus zero before. Two matching order codes made search direction matter 138 times in 2,304 questions versus nine. We dropped special GROUPBY tables that displaced blanks and totals.
- Ignoring redundant typing flags would merge just 12 of 171,399 saved questions. During simplification we compare the actual formula and cells. That cut 19,312 questions to 17,156 for 141 distinct cases across 11 functions replayed against `1662237df`. Both runs gave the same 140 examples and one agreement when asked alone.
