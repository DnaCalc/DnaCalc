# Rules every view keeps

The engine is judged by Excel. The UI cannot be, because it is where DNA Calc differs from Excel on purpose. These
rules say what is right there. A UI fuzzer checks those that need no page (see "The fuzzer" below); the others guide
tests and reviews. The names of the parts are in [UI_MODEL.md](UI_MODEL.md).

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

## The fuzzer

`cargo xtask ui-fuzz run [--seconds <s>] [--seed <n>] [--out <dir>]` opens an empty workbook, sends it up to 14 random
things a person does (entries, edits of every kind, Undo and Redo, selections, previews and questions) as a view would,
and checks the rules after each. It needs no browser and no Excel. The program is `tools/ui-fuzz`.

| Rule | What is compared |
|---|---|
| 2 | After each accepted edit: one more undo step, Undo gives what was there, Redo gives what the edit made |
| 3 | A preview, a selection or a question leaves the content and the undo history as they were |
| 5 | A refusal leaves the content and the undo history as they were; an accepted plain entry is in its cell |
| 6 | What a second view was sent equals what it reads afresh |
| 7 | An edit made against an older state is refused with nothing changed, or is one edit that Undo takes back |
| 9 | A view that connects now reads the same as the one that was there |

The content is the sheets with rows 1 to 16 and columns A to J, their row and column sizes, conditional rules, names and
tables. Values that wait for F9 under manual calculation, and the numbers of circular references, are left out of the
comparison of Undo, because they depend on what was calculated before.

A broken rule is cut down to a few steps and written to `<dir>/findings`; `cargo xtask ui-fuzz check <case.json>` runs it
again. The run ends with exit code 1 when it found something without a bead. A fault that has a bead gets a line in
`tools/ui-fuzz/known.tsv`, and its repair takes the line out.

### In the page

`cargo xtask app fuzz classic-preview [--bundle <dir>] [--seconds <s>] [--seed <n>] [--out <dir>] [--replay <case.json>]`
does random things with a real mouse and keyboard in the page in Chrome: clicks, keys, typing, the wheel, zoom, frozen
panes, hidden and filtered rows, dialogs, keys at full speed, and scrolling while a slow formula is calculated. About one step a second; the
program is `tools/xtask-harness/src/app_fuzz.rs`. It asks where things stand and what the picture looks like, not how
the grid draws, so it outlives a change of the drawing.

| Rule | What is compared |
|---|---|
| A click selects the cell under it | The middle of a random visible cell |
| The selection box fits its cells | Its corners and those of the first and last selected cell, two pixels apart at most |
| The editor stands on its cell | Their upper left corners |
| What changes nothing leaves the picture | The grid before and after F2 and Escape, scrolling away and back, zooming away and back |
| The picture is the one a fresh drawing gives | The grid before and after `dnacalcGrid.redraw()`, where the grid offers it |
| Scrolling goes on during a calculation | The sheet moves within two seconds after the wheel |
| A dialog left with Escape | It is closed, the workbook is unchanged and the keyboard is back in the grid |
| The page does not fail | No panic and no fault on the page's record |
| The picture and the pointer agree where a cell is | The places in `dnacalcGrid.report()` and those of the page's cells |
| Fast keys do what slow ones do | One case in five: the same random keys in two pages, at once and with a rest after each; then the cells, formats, selection, open entry and dialog |

A finding is a folder with the few steps it takes and, for pictures, the
expected one and the one seen. The scrolling rule needs a machine that is not busy with something else.

Not checked beneath the page yet: the selection after a refusal (rule 5), late and repeated replies (rule 7), objects such as charts and
shapes, notes, and everything marked "Page".

## Sorting what a fuzzer finds

1. **A fault:** a rule is broken. It gets a bead and a test.
2. **A decided difference:** it is in the table above, and the fuzzer learns to leave it out.
3. **A missing rule:** nobody has said what is right. The rule is written here first, then the finding is judged.
