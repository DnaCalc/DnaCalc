# The Board: a list as cards in lanes

The Board shows the rows of a list as cards. The cards stand in lanes, one lane for each value of a column: a list of jobs with a Status
column has a lane for each status. Drag a card to another lane, and the new status is entered in its row. A card is a row of your worksheet,
and nothing is copied: what you change in the grid shows on the Board, and the other way round.

Open it from the menu at the top right, which carries the name of the view you are in. This page says when a board is worth having, how to set one up,
and how to take it further. The last part is for [an AI agent that sets one up for you](#for-an-agent).

## When a board helps, and when not

| A board helps with | It doesn't help with |
|---|---|
| Work that goes through steps: tasks, orders, deals, repairs, applicants | A calculation, such as a budget or a loan |
| Rows that are shared out: by person, by region, by month | A list where no value comes back, such as prices or measurements |
| Seeing how many there are in each step, and what they add up to | A list with hundreds of different values in every column |

Ask one question: **is there a column whose few values come back in many rows, and do I want to see the rows apart by it?** If the values change as
the work goes on, a board is at its best, because moving a card is then the whole job. If the values stay as they are, such as a
region, you still have a good picture, but little to move. If there is no such column, another view suits the workbook better.
[Which view for what](views.md) has the others.

## The first time

In a workbook that has no board yet, the Board opens with a page that asks three things. Nothing is made until you press **Make this board**, and
your worksheets stay as they are.

1. **What are the cards?** The lists that DNA Calc found in the workbook. Each says what it is worth as a board: *Suits a board*, *Can be a
   board* or *Not much of a board*, with the reason. If none suits, the page says so. You can still make one. When a
   workbook has many lists that don't suit, they are folded into one line.
2. **What makes the lanes?** The columns that could, the likeliest first, and a picture of the lanes with the number of rows in each.
3. **Can cards be moved?** Whether a card can go to another lane, and if not, why. Where it can, you may still switch it off.

An empty workbook has no list to show. Start with one of three ready boards, Tasks, Sales or Kanban, or type the names of your own lanes. Each
is an ordinary Excel table, with your lanes as the allowed values of its column.

## Which lists it finds

A list is a row of headers with rows under it. It doesn't have to be an Excel table.

| List | Found by |
|---|---|
| An Excel table | Its name |
| A named range of more than one row and column | Its name |
| The result of a formula, such as `=FILTER(…)` or `=SORTBY(…)` | Its headers, typed or also from a formula. Columns may come from several formulas beside each other |
| Typed cells | Their headers. There can be several lists on a worksheet, with empty cells between them |

The widest list of a worksheet without a table or a named range is called after the worksheet. Others are called by their first cell, such as `Sheet1!G2`. Give the
cells a name, or make a table of them, if you want a better name.

**A list is missing?** Under that line you can say where its headers are, for example `Sheet1!B4:F4`. The list is then everything under those
cells, down to the first empty row. DNA Calc looks at the first 12 worksheets by itself, and at 24 lists that aren't tables or names.

What each kind can do:

| | Table | Typed list | Named range | From a formula |
|---|---|---|---|---|
| Move cards | yes | yes | yes | no, they move when the inputs change |
| Add cards | yes | yes | no | no |
| Totals, figures, search | yes | yes | yes | yes |

A table is the best choice for a list that grows: a new row gets the formulas and the allowed values of the rows above it.

## When a card can be moved

Moving a card enters one value in one cell. So a card can be moved when you could type in that cell. In these cases it can't, and the Board says
which one it is in a line above the lanes:

- **A formula gives the value.** If Status is `=IF([@Paid],"Done","Open")`, the card moves when Paid changes. Change that in the Row panel.
- **A formula makes the rows.** Make a board of the list that the formula reads, if you want to move its cards.
- **The cell is locked on a protected worksheet.** Unlock the column in Format Cells, or unprotect the worksheet.
- **The lanes are months.** A month is not a day, so DNA Calc doesn't guess one. Change the date in the Row panel.
- **The workbook is open for reading only.**
- **You switched it off.** Under **Cards**, take the tick from **Cards can be moved**. Use it for a board that people should only look at. The same place has a tick for
  **Cards and lanes can be added** and one for **Values above the lanes can be changed**.

These ticks belong to this board. The cells can still be changed in the grid. To keep people from changing them at all, use Excel's Protect
Sheet, which the Board follows.

If the column has data validation in Excel, the Board keeps to it, and the allowed values of a typed list are the lanes, also those without a card.

## Working with the cards

| To | Do this |
|---|---|
| Move a card | Drag it, or press Ctrl with the left or right arrow |
| Add a card | **+ Card** at the end of a lane, or N |
| See and change every field of a card | Double-click it, or press Enter. The **Row panel** opens |
| Find cards | Type in **Find cards**, or press / first |
| See only some rows | **Columns**, then click a value |
| Go from card to card | The arrow keys |
| Take a step back | Undo. Each move is one step |

The cards in a lane stand in the order of the rows, so sort the list in the grid to change it. A lane begins with 20 cards, and **Show more** brings the
next. If a column has more than 12 values, the Board shows the 12 largest lanes and one for all others; **Show each** opens them.

## What you can choose

- **List**: another list, or a new one.
- **Lanes**: the column that makes the lanes. A column with dates makes a lane for each month.
- **Across**: a second column, which divides the lanes into rows, for example by owner. A card can be moved both ways.
- **Total**: a column that is added up for each lane.
- **Columns**: what every column holds, with its most frequent values. Make lanes from any of them there.
- **Cards**: the title of a card, the fields it shows, whether lanes without a row are hidden, and the three ticks above.
- **+ Lane**: one more lane. Its name also becomes an allowed value of the column, if that has a typed list of them.

**Colours and icons.** A card shows the conditional formatting of its cells: fill, font colour, data bar and icon. So a rule in the worksheet that makes late
dates red makes them red on the Board too. Change the rule in the grid.

**Several boards.** The name at the top left opens the list of boards. Add one for another list, or a second one for the same list with other lanes, for example one by status
and one by owner.

## Show more of the workbook on the board

**Figures** puts other cells and formulas of the workbook on the board. There are four places, with up to four figures in each. A figure has a label and a
formula, and every formula is an ordinary Excel formula with one addition: a word that stands for the lane or the card.

| Place | What the formula is about | Example |
|---|---|---|
| **Above the lanes** | The whole board | `=Plan!A1:B4` or `=SUM(Jobs[Value])/Target` |
| **On each lane** | `Lane` is the value of the lane | `=SUMIFS(Budget[Amount],Budget[Stage],Lane)` |
| **On each row across** | `Across` is the value of the row | `=SUMIFS(Team[Hours],Team[Name],Across)` |
| **On each card** | `[@Column]` is a value of the card's own row | `=SUMIFS(Hours[Hours],Hours[Job],[@Job])` |

**With one press.** When another list belongs to this one, the Figures menu offers the formula as a button. A list with one row for each lane, such as Stage, Limit and Owner, gives a figure
for each of its columns. A list with many rows for each card, such as hours for each job, gives their sum and their number.

**Values you can change.** A cell above the lanes that holds a typed number or date is a field. Type another value there and the cell
changes, and with it everything that reads it: a target, a rate, today's date. Cells with a formula, locked cells and text are only shown, except
that a single cell with typed text can be changed too.

**Rows that belong to a card.** When another list has a column that names the card, the Row panel shows those rows under the card's own fields: the hours of a
job, the visits to a client. **Add one for** and the card's name adds a row there with the name filled in. Press a row to see it, and **‹ Back to** returns to the card.
For this, the two columns need the same header or mostly the same values, and the card's value must be the only one of its kind in its list.

**In Excel too.** The formula of a figure belongs to the board, and Excel doesn't show it. If a figure on the cards is of use in the worksheet,
press **To table** beside it: the formula becomes a new column of the table, and the card shows that column.
Every row reads the same other cells as the cards did; only `[@Column]` changes with the row.

Good to know:

- In lanes by month, `Lane` is the first day of the month: `=SUMIFS(Jobs[Value],Jobs[Due],">="&Lane,Jobs[Due],"<"&EDATE(Lane,1))`. An empty value is `""`.
- A figure follows its cells when rows are inserted or a worksheet or table gets another name. It doesn't follow a defined name or a column
  that gets another name: write the new name in the formula.
- A figure doesn't call functions from VBA or add-ins. Put such a formula in a cell and show the cell.
- At most 20 rows and 10 columns of cells show above the lanes.

## Ideas to start from

| You want | Do this |
|---|---|
| A limit for the work in progress | A small list with Status and Limit. In **Figures**, under **On each lane**, press the button for Limit |
| A warning when a lane is over its limit | On each lane: `=IF(COUNTIFS(Jobs[Status],Lane)>XLOOKUP(Lane,Limits[Status],Limits[Limit],9999),"Over the limit","")` |
| How long a card has been waiting | On each card: `=TODAY()-[@Since]&" days"` |
| Late cards in red | In the grid, a conditional format on the date column. The card shows it |
| The share of the target that is won | Above the lanes: `=SUMIFS(Deals[Value],Deals[Stage],"Won")/Target` |
| Who has how much to do | **Across** by owner, and on each row across: `=COUNTIFS(Jobs[Owner],Across,Jobs[Status],"<>Done")` |
| A board of only the open jobs | In a cell `=FILTER(Jobs,Jobs[Status]<>"Done")` with headers above it. Its cards can't be moved, because a formula makes them |
| A plan by month | **Lanes**, a column with dates |
| People only look | **Cards**, take the three ticks away. For a page of its own, put the board in an App |

**On an App page.** An [App](views.md#app-a-page-for-people-who-use-the-workbook) is a page for people who use a workbook and needn't see its cells. In the **App builder**,
under **Tables and charts**, press the button with the table's name and *as a board*. The page shows the table the way the Board draws it.

## What is kept, and where

The boards are kept in the workbook: the lanes, the fields, the figures and the ticks. Save the workbook as an Excel file and they are in it. Excel keeps
them and doesn't show them. A search and the values you limited the rows to are not kept. Each choice is one step of Undo. Deleting a board
leaves the list as it is.

The values above and on the cards are calculated by the same engine as the worksheet. The Board itself calculates nothing.

Not there yet: an order of cards of your own within a lane, and the card that you chose as a value for a formula in a cell.

## For an agent

This part is for an AI agent, or a script, that reads this page to make a board in a workbook file. To help someone who has only a vague idea:

1. Run `dnacalc text Book.xlsx` and find the lists: headers with rows under them. Ask what one row is, if that isn't clear.
2. Look for a column whose few values come back and say how far the work is. Without one, look for who, where or a date. If there is none, say that a
   board won't help, and [which view might](views.md).
3. If the idea needs something the list lacks, such as a Status column, a list of limits or a due date, propose that as an ordinary change of the workbook first.
4. Choose what belongs on the cards. Three or four fields are enough. Put sums on the lanes, and a target above them.
5. Write the board, and check the formulas: `dnacalc` refuses what it can't calculate.

`dnacalc view list Book.xlsx` prints the boards that a workbook has. `view set` puts one in:

```sh
dnacalc view set Book.xlsx jobs.json --out Book.xlsx --json
```

`jobs.json` is the whole board:

```json
{
  "view": "board",
  "name": "Jobs by status",
  "body": {
    "list": "Jobs",
    "boards": {
      "Jobs": {
        "lanes": { "column": "Status" },
        "bands": { "column": "Owner" },
        "total": "Value",
        "title": "Job",
        "fields": ["Owner", "Due"],
        "figures": {
          "head": [{ "label": "Target", "formula": "=Plan!B2" }],
          "lanes": [{ "label": "Limit", "formula": "=XLOOKUP(Lane,Limits[Status],Limits[Limit],\"\")" }],
          "cards": [{ "label": "Hours", "formula": "=SUMIFS(Hours[Hours],Hours[Job],[@Job])" }]
        },
        "fixed": { "cards": false, "new": false, "values": true }
      }
    }
  }
}
```

| Member | What it is |
|---|---|
| `name` | What the list of boards shows. A board of the same name is replaced, otherwise one is added |
| `list` | The list to show: the name of a table or a range, the name of the worksheet for its widest typed list, or a first cell such as `Sheet1!G2` for another |
| `boards` | How each list is drawn, under its name |
| `lanes`, `bands` | The column that makes the lanes, and the one for **Across**. With `"month": true` a date column makes months |
| `total`, `title`, `fields` | Column names. What you leave out the Board chooses by itself |
| `hide_empty` | `true` hides lanes without a row |
| `added` | Names of lanes that have no card yet |
| `figures` | `head`, `lanes`, `across` and `cards`, at most four in each, with `label` and `formula` |
| `fixed` | `true` switches off: `cards` for moving cards, `new` for new cards and lanes, `values` for changing values above the lanes |

Formulas are in English with commas, as in the file. When the board is next changed in DNA Calc, it ties them to their cells, so that they follow inserted rows; the
printed form then shows the formula in parts, with a number for each reference. Leave those parts alone, or write the whole formula again.

The workbook must be closed while you write the file. In a workbook that is open, [a connected agent](your-own-agent.md) can change cells, but not yet make a board.
