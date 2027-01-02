# The Board

Built in `apps/dna-view-board`. The Board shows the rows of a list as cards, in a lane for each value of a column. It is a view of the same
workbook as the grid: a card is a row, a lane is a value, and moving a card enters that value in the row's cell. It works out no number itself.

The guide for people and agents is [docs/user/board.md](../../user/board.md). This page is about how it is built and why.

## Where the cards come from

Govert, 2 January 2027: "We should not require a real Excel named 'Table' for the view integration to work [...] It might be the result of one or
more dynamic array expansions, or just typed."

| Kind | Found by | Can take a new row |
|---|---|---|
| Table | the workbook's tables | yes, as when the table's corner is dragged; with a totals row or something under it, a row is inserted |
| Named list | a name that covers more than one row and column, also one a formula spills | no, its rows belong to where the list is |
| Plain list | rows of headers with something under them, down to the first empty row; several on a worksheet, also beside a table; typed, spilled, or spilled side by side | yes where the rows are typed, in the row under the last |

On a worksheet without a table or a name, the widest header row is the list that has the worksheet's name. Every other one must stand apart: empty cells around
its headers, and at most one filled cell above (a caption). It is called by its first cell, `Sheet1!G2`. This is a guess by
form (`model::plains`, `sources::apart`), so a person can point out headers that it missed; those are kept in the document (`heads`). Limits: 12
worksheets, 24 plain lists.

The Board opens with the list on the active worksheet, else with the first.

There is no Name Box, formula bar or row of sheet tabs around it. The List box goes to the lists of every worksheet, and the Row panel shows and
changes all fields of a card; a formula's text shows when the mouse is on its value there.

## Where it starts

Govert, 2 January 2027: "Every book does not lend itself to this, so the language should also inform when this is useful, and allow an expectation to form
about when it might be or not, rather than forcing a view that is not helpful."

A workbook that has no board shows the set-up page (`setup.rs`) first, and so does a board that is added. It says what a board helps with and what not,
looks at up to 12 lists, and gives each a verdict with a reason:

| Verdict | When |
|---|---|
| Suits a board (`Fit::Steps`) | a column called status, stage, state or the like has a few values that come back |
| Can be a board (`Fit::Groups`) | another column has values that come back, or there are dates |
| Not much of a board (`Fit::Poor`) | neither; the reason is said |

Then it asks what makes the lanes, with a picture of them, and whether cards can be moved. Nothing is written before **Make this board**. If no list
suits, none is chosen for the person, and the page says that this is fine. Under it are the ready boards (tasks, sales, Kanban, own lanes), each an
Excel table with a list of allowed values on its lane column. The headers, their allowed values and the table over them are three steps of Undo,
and a column that is added up from the start is a fourth.

The overview of the columns (**Columns**) shows what each holds, its largest values with their counts, and a button that makes lanes from it. A date makes
lanes by month. A column with more than 200 different values makes none.

## When a card can be moved

Govert, 2 January 2027: "We should be able to tell whether a board is draggable or not, based on whether the selector is a formula, protected etc, or editable
by the drag gesture. Draggable should also be optional even if editable."

`model::Hold` has the reasons, and each says itself (`told`): the workbook is for reading only, moving is switched off for this board, lanes are
months, the lane's cell has a formula, a formula makes the rows, the cell is locked on a protected worksheet. The set-up page, the line above the lanes and
the keys all say the same words. A board's own switches are `Setting::fixed`: cards, new cards and lanes, values above the lanes. They are no protection: the
grid changes the cells as before.

## Large lists

Counts, totals and the rows of each lane come from one formula that the engine evaluates without a change to the workbook
(`WorkbookQuery::EvaluateDraftPart`); only the cells of the cards on the screen are read. A lane begins with 20 cards. More than 12 values are the
12 largest and one lane for the rest. The facts about the columns of a list of more than 2,000 rows are read when it is opened and when the
overview is, not at each change.

## Choices, and where they are kept

A workbook can hold several boards (Govert, 29 December: "a View is a Workbook thing, not a Worksheet thing, we can have multiple views of the
same type, with not only different skins, but also different data bindings to the workbook"). Each is a document of this view with a name, the
list that was chosen for it, and how it draws that list. A board that nobody chose a list for shows the one on the worksheet in front. A board that was added
asks for its list first: one that the workbook has, or a new one. The list of boards is `dna_kit::kept`, the same for every view.

Lanes, the column across, the total, the title and fields of a card, empty lanes and lanes that were added are kept in the board's document,
under the name of the list. They take one step of Undo each. A search, a value that rows are limited to and the number of cards
belong to the window, and stay with the workbook they were made for. A Board that a page places has its choices from the page, or from the
workbook's own board of that list.

`dnacalc view list` and `dnacalc view set` read and write these documents in a file; docs/user/board.md describes the format.

A new lane is added to the column's typed list of allowed values. Where it has none, the Board keeps the lane until a card is in it.

## Figures: what the board shows of the rest of the workbook

Govert, 2 January 2027: "Let's add limited customizability to the board, so I can bring some ranges (or just a formula), or from the sheet into
the board as an overall header, and some formula into a card header (but then how do we paramaterise with the card header/selector?)"

The Figures button has four places, with at most four figures in each, every one a label and a formula:

| Place | The formula is about | Example |
|---|---|---|
| Above the lanes | the workbook | `=Overview!A1:B4`, `=Target`, `=SUM(Jobs[Value])/Target` |
| On each lane | `Lane`, the lane's value | `=SUMIFS(Budget[Amount],Budget[Stage],Lane)` |
| On each row across | `Across`, the row's value | `=SUMIFS(Team[Hours],Team[Name],Across)` |
| On each card | `[@Column]`, a value of the card's own row | `=SUMIFS(Hours[Hours],Hours[Job],[@Job])` |

- `[@Column]` works in every kind of list, also in a named and a plain one, where a cell's formula could not say it. The board writes it as
  `INDEX(column, row)` before the engine gets it. `Jobs[@Job]` is the same on a board of Jobs; another list's row, `[#This Row]` and a span of
  columns are refused with a reason.
- `Lane` is the parameter of a `LAMBDA`, so inside the formula it comes before a name Lane that the workbook has. In lanes by month it is the
  first day of the month: `=SUMIFS(Jobs[Value],Jobs[Due],">="&Lane,Jobs[Due],"<"&EDATE(Lane,1))`. Empty cells are `""`. The lane of all other
  values and the lane of errors have no figure.
- The engine gets one formula for each figure, a `MAP` over the cards that are drawn or the lanes, so a long list costs no more.
- Cells above the lanes show what the worksheet shows, each with its own number format, at most 20 rows and 10 columns. A formula has the number
  format of the first cells it reads when its result is of the same kind (a sum of money, not a count or a share); `TEXT` says another.
- More than one value on a card or lane stand after each other, with commas.
- VBA and add-in functions are not called for a figure. Put them in a cell, and show the cell.

The formulas are kept in the board's document, with the settings of the list. They are formulas that only the board has: Excel keeps them in the
file and doesn't show them. A reference to cells or a table stands on an anchor, as a part of an App does, so it goes along when rows are
inserted, a worksheet or a table gets another name, and with Undo. Where its cells are deleted it is `#REF!`. A defined name or a table column
that gets another name is not followed. A document written by hand or by an agent can have a formula as one text (`"formula": "=..."`). The next change to
the board takes it apart into anchored references.

## The other links with the workbook

Built on 2 January 2027 in the order of the proposal "How a Board and its workbook can work together".

1. **Lanes with a row of their own** (`links::of_lanes`): a list with one row for each lane, at most 200 rows, with the lanes' values in one of its
   first four columns. The Figures menu offers a figure for each of its other columns.
2. **Chosen cells above the lanes** can be changed there when they hold a typed number or date, unless locked or switched off. An App page can have a board: a part
   `board` bound to a table (slot `rows`) is drawn as the workbook's own board draws that list; `moves: false` fixes it.
3. **Conditional formatting** of a card's cells shows on the card: fill, font colour, data bar, icon. **To table** writes a card's figure as a new table column.
4. **Rows that belong to a card** (`links::of_rows`): another list with a column of the same name, or one where at least 80% of the texts are values of a column of
   this list whose values are all different. The Row panel shows them and can add one; the Figures menu offers their sums and number.

Left out: the card that is chosen, as a value in a cell. Several windows, Undo and a saved file would each need an answer to whose choice it is. In an App, where the App owns
the page, it makes sense.

## Keys

Arrows go from card to card, and with Ctrl the left and right ones take the card along. Enter opens the Row panel, N a new card in the same
lane, / the search, C the overview. Esc closes what was opened last.

## Not done

- The order of cards in a lane is the order of the rows. A rank of their own would need a column for it.
- A formula in a plain list is not continued into a new row; a table does that.
