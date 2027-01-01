# The Board

Built in `apps/dna-view-board`. The Board shows the rows of a list as cards, in a lane for each value of a column. It is a view of the same
workbook as the grid: a card is a row, a lane is a value, and moving a card enters that value in the row's cell. It works out no number itself.

## Where the cards come from

| Kind | Found by | Can take a new row |
|---|---|---|
| Table | the workbook's tables | yes, as when the table's corner is dragged; with a totals row or something under it, a row is inserted |
| Named list | a name that covers more than one row and column, also one a formula spills | no, its rows belong to where the list is |
| Plain list | on a worksheet without a table: the first row with the most texts side by side and something under it, down to the first empty row | yes, in the row under the last |

The Board opens with the list on the active worksheet, else with the first.

There is no Name Box, formula bar or row of sheet tabs around it. The List box goes to the lists of every worksheet, and the Row panel shows and
changes all fields of a card; a formula's text shows when the mouse is on its value there.

## Where it starts

1. **Nothing in the workbook.** Three ready boards (tasks, sales, Kanban) or lanes of the person's own. Each is an Excel table with a list of
   allowed values on its lane column, on the empty worksheet that is there. The field for the first card is open at once. The headers, their
   allowed values and the table over them are three steps of Undo, and a column that is added up from the start is a fourth.
2. **A list with an obvious column.** A few typed values that repeat, best in a column called status, stage, state or the like. The Board opens
   with its lanes.
3. **A list without one.** The overview of the columns: what each holds, its largest values with their counts, and a button that makes lanes
   from it. A date makes lanes by month. A column with more than 200 different values makes none.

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
belong to the window, and stay with the workbook they were made for. A Board that a page places has its choices from the page.

A new lane is added to the column's typed list of allowed values. Where it has none, the Board keeps the lane until a card is in it.

## Keys

Arrows go from card to card, and with Ctrl the left and right ones take the card along. Enter opens the Row panel, N a new card in the same
lane, / the search, C the overview. Esc closes what was opened last.

## Not done

- The order of cards in a lane is the order of the rows. A rank of their own would need a column for it.
- A formula in a plain list is not continued into a new row; a table does that.
