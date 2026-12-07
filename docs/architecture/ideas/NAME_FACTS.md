# Excel facts about names for the presenter and the boxes view

Answer 17 (`docs/architecture/review-2026-11/pro/17-host-to-skin-ir-answer.md`, E3 and E7) asked
what Excel does with dotted names, LET and LAMBDA locals, sheet-local names, array names and
named cycles. This note records the value answers and what they mean for the formula-name
presenter rules of section 3.7 (dc-1nbp.23; the linked-boxes design is
[LINKED_BOXES_SKIN.md](LINKED_BOXES_SKIN.md), its bead dc-lvlj).

## Source

Excel 16.0.20625.20174 (64-bit, AMD Family 23 Model 96, iteration off), through Touchstone sheet
cases on 2026-12-07 (lane pt10): `crates/calc-host/tests/fixtures/dc_1nbp_23/` holds the three
requests (`e3-touchstone.json`, `e7-touchstone.json`, `e7b-touchstone.json`), Excel's raw answers
and the scripts that asked them. The Windows lane's ww4 run
(Excel 16.0.20527, 2026-11-22, R2 `research/names-recheck`) recorded the same E3 binding branches,
21 legality cases and the rename and delete/add save-reopen branches; those stay on R2.
The calc-host test `dc_1nbp_23__dotted_names_bind_as_excel_and_name_cycles_are_name_errors`
(`crates/calc-host/tests/names.rs`) builds each case through the session's own commands and
compares all 51 answered cells: 48 match exactly. Before this note's two engine changes (a
qualified name falls back to the workbook's; a name that reaches itself is #NAME?) 30 matched and
21 were refusals or differences. The three left are dc-effu3's.

## Answers

Workbook names `Box.Input` = 11 and `Input` = 19, and a Sheet2-local `Box.Input` = 29:

| Formula | Sheet1 | Sheet2 |
|---|---|---|
| `=Box.Input` | 11 | 29 |
| `=LET(Input,100,Input+Box.Input)` | 111 | 129 |
| `=LAMBDA(Input,Input+Box.Input)(100)` | 111 | 129 |
| `=Box.Input+SUM(1,2)` | 14 | 32 |
| `="Box.Input"` | text `Box.Input` | text `Box.Input` |
| `=Input` | 19 | 19 |
| `=Sheet1!Box.Input` | 11 | 11 |
| `=Sheet2!Box.Input` | 29 | 29 |

- `Box.Array` = `=SEQUENCE(2,2)`: `=Box.Array` in a cell spills 2x2 (1, 2; 3, 4);
  `=ROWS(Box.Array)*10+COLUMNS(Box.Array)` is 22 and `=SUM(Box.Array)` 10.
- A name whose evaluation reaches itself is `#NAME?` (ERROR.TYPE 5; `IFERROR(M,7)` is 7) with
  iteration off: `M` = `=M`; `Box.S` = `=Box.S+1`; `K` = `=Sheet1!$A$1+K`; `Box.A` = `=Box.B+1`
  with `Box.B` = `=Box.A/2`, defined in either order; the undotted `NA` = `=NB+1` with
  `NB` = `=NA/2`. It is decided as the name is evaluated, not when it is defined: `X` =
  `=IF(FALSE,X,1)`, `Y` = `=IF(TRUE,1,Y)` and `Z` = `=LET(a,Z,1)` are 1, and a LAMBDA a name
  holds may call the name (`Fact` = `=LAMBDA(n,IF(n<2,1,n*Fact(n-1)))`, `=Fact(5)` is 120). A
  forward reference is not a cycle: `Box.P` = `=Box.Q+1` with `Box.Q` = 5 is 6 whichever is
  defined first.
- A name qualified by a sheet that holds no name of that spelling is the workbook's:
  `=Sheet1!Box.Input` is 11 from either sheet, `=Sheet1!Loc` with workbook `Loc` =
  `=Sheet1!$A$1+1` is 1, and `=Sheet1!Rel` with workbook `Rel` = `=Sheet1!B1` is 0.
- A LAMBDA value used as an operand or IS argument (`H` = `=LAMBDA(x,x+H)`, `=H(1)` #VALUE!;
  `G` = `=LAMBDA(x,G)`, `=ISERROR(G(1))` FALSE and `=ERROR.TYPE(G(1))` #N/A) follows the rule
  dc-effu3 records for a function value.

## What this says about the presenter rules (answer 17, section 3.7)

| Rule | Facts |
|---|---|
| `LET(Input1,7,MyCell.Input1+Input1)`: keep the external occurrence qualified | Confirmed: a LET or LAMBDA parameter shadows a workbook name of the same spelling (111, not 30), so shortening `Box.Input` to `Input` inside the LET would bind the local. |
| An existing unqualified workbook or sheet name keeps Excel's resolution | Confirmed: `Input` stays the workbook name (19) beside `Box.Input`; the dotted name is one name, not a qualifier. |
| Sheet-qualified name: drop the qualification only when the meaning is kept | Confirmed: on Sheet2 `Box.Input` is the local 29 and `Sheet1!Box.Input` the workbook 11 (Sheet1 has no local), so dropping `Sheet1!` there changes the value. |
| Strings keep string semantics | Confirmed: `="Box.Input"` is the text. |
| Array names | A cell that reads an array name spills it; the spill belongs to the consuming cell. |
| Linked-box cycles through names | A named cycle is `#NAME?`, not an iteration; a boxes view must show Excel's `#NAME?` and must not solve it. Iteration on was not asked (the service runs with iteration off). |
| Sheet-qualified spelling of a workbook name | `Sheet1!Name` names the workbook's name when Sheet1 holds none, so a presenter may show such a spelling, but it changes meaning as soon as Sheet1 defines its own. |

Not answered here: rename and delete/add (ww4, R2), keyboard and Name Manager entry, relative
names in two windows (E2), iteration on for named cycles. They stay with dc-1nbp.23.
