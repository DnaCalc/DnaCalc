# Rules every view keeps

The engine is judged by Excel. The UI cannot be, because it is where DNA Calc differs from Excel on purpose. These
rules say what is right there. A UI fuzzer will check them; until it exists they guide tests and reviews. The names of
the parts are in [UI_MODEL.md](UI_MODEL.md).

The line between the two is the message a view sends (`WorkbookRequest`, level 7 of the model). Above it a view may
behave as we decide. From the message on, the workbook does what Excel does, whichever view, library or platform sent
it. Reading typed text such as `1/2` or `=sum(a1)` is therefore Excel's, although it starts at the keyboard.

## The rules

"Messages" means a rule can be checked without a browser, by sending requests to the host and reading its replies and
frames (`calc-skin-host/tests` does so for chosen cases). "Page" means it needs the real page.

| # | Rule | Checked by |
|---|---|---|
| 1 | **Same command.** Every place that offers a command gives the same command id, with the same arguments, under the same condition. | Page: collect the places, run each, compare the messages |
| 2 | **One edit, one undo step.** Undo brings back everything the step changed, and Redo brings it again. | Messages |
| 3 | **Looking changes nothing.** Changing the view, the panels, the look, the scroll place or the selection sends no edit. | Messages for what was sent, Page for the switch |
| 4 | **Disabled means nothing happens.** This holds also when the condition ends while a menu, a drag or a press is under way. | Page |
| 5 | **Refused means nothing changed, and says why. Done means done.** After a refusal the workbook, the undo history and the selection are as before. After an acceptance the change is there. | Messages |
| 6 | **Two views agree.** Once both have received everything, they show the same workbook, and what a new view reads afresh is the same. No picture mixes two states. | Messages for the content, Page for the picture |
| 7 | **Timing does not matter.** Replies that come late or slowly, and requests repeated after a lost connection, end in the same state. An edit made against an older state is applied whole or refused as a conflict. | Messages |
| 8 | **Typed text is not lost.** An open entry is committed, kept as a draft, or given up by the person. It never disappears because something else happened. | Page |
| 9 | **Coming back finds the same place.** After a reload or a reconnection the workbook is the same, and so is what the view promises to keep. | Messages for a reconnection, Page for a reload |

## Exact words where a rule could be misread

- **Rule 1.** Compare the id and the arguments, as many ribbon entries share an id. An arrangement may withhold a command;
  then its place is absent, not disabled.
- **Rule 2.** Volatile formulas such as RAND and NOW take new values when they are calculated again, so compare inputs,
  formulas, formats and structure, and the values of the rest. A draft held in the Notebook is not an edit yet. Undoing a
  macro is designed and tried but not promised in the first version ([D-04](ledger/decisions.md#d-04)).
- **Rule 3.** An open entry goes along when the view changes. A press in the other of two views first commits the open
  entry, as a press elsewhere in the grid does, and that one edit is allowed. "Keep" in the Notebook writes to the
  workbook's view part ("Layout edited"), because the person asked for it.
- **Rule 5.** Checking the answer is not enough. There have been commits that answered Ok and dropped the edit, because
  the preview had no entry for that kind of change. Compare the workbook with what was asked.
- **Rule 7.** The carriers keep messages in order. The rule is about when they arrive, and about a connection that ends
  between a request and its reply.

## Differences from Excel that are decided

A difference listed here is not reported again. One that is not listed is a fault or a missing decision.

| Difference | Where decided |
|---|---|
| Undo belongs to one workbook. In Excel it runs across the open workbooks. | [ledger/clusters.md](ledger/clusters.md), CL-04-30 |
| Save, Undo and Redo stand in the title bar in every built-in view. | [UI_MODEL.md](UI_MODEL.md), rule 2 |
| The Quick Access Toolbar has no AutoSave, so Save is Alt+1 where Excel has Alt+2. | Quick Access Toolbar work, U2.05 |

The ribbon's own differences are not collected here yet. That whole-sheet Print Selection is refused is a gap
(dc-971p.57), not a decision.

## Sorting what a fuzzer finds

1. **A fault:** a rule is broken. It gets a bead and a test.
2. **A decided difference:** it is in the table above, and the fuzzer learns to leave it out.
3. **A missing rule:** nobody has said what is right. The rule is written here first, then the finding is judged.
