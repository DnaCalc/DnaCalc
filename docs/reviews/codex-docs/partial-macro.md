# A failed macro run replaces a complete report with the first edit only

**High when a script reuses an output name.** Linux CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guide and sample at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Put the released CLI on PATH. Copy `apps/dna-calc-preview/tests/fixtures/macro-prompts.xlsm` to a new directory as book.xlsm. The sample increments B2, asks two questions, writes the answers in B3:B4 and increments B5 at the end.
2. Create replies.json containing `{"msgbox_default_button":true,"inputbox":{"Who checked them?":"QA"}}`. Use the macro command from `docs/user/agents.md` with this sample. Run `dnacalc run book.xlsm --macro Module1.Ask --macro-level guarded --out After.xlsm --answers replies.json --json`.
3. Run `dnacalc get After.xlsm B2 B3 B4 B5 --json`. The completed output holds 1, 7, [QA], 1.
4. Run again without answers, keeping the output filename. Use `dnacalc run book.xlsm --macro Module1.Ask --macro-level guarded --out After.xlsm --json`, then `echo $?`. Repeat the read in step 3.
5. Retry from that saved output with `dnacalc run After.xlsm --macro Module1.Ask --macro-level guarded --out retry.xlsm --answers replies.json --json`. Read the same cells in retry.xlsm.

**Observed** — Step 4 exits 1 and reports that MsgBox is unavailable. It also reports a save. The complete After.xlsm has been replaced by a workbook containing 1 in B2 and three empty cells. Step 5 succeeds but gives **2, 7, [QA], 1**. All four cells in book.xlsm remain empty.

**Expected** — A failed command can destroy the previous output and leave a file with only part of the requested changes. The macro instructions need to explain that risk. Use a fresh output path per attempt, check the exit status and invocation outcome before replacing an accepted report, and retry from the untouched input. Section 6 of the Linux guide already advises a new file. The missing warning concerns what is saved when a macro stops, independently of why the question went unanswered.

**Reproduction** — 2/2 separate folders and fresh command processes. In both, a single completed run from the original kept both counters at 1.
