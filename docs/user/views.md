# Which view for what

DNA Calc can show one workbook in several ways. The grid is Excel's. The others each suit one kind of work, and none suits every workbook. This page
helps you choose, says how each view is set up, and what you can do with it once the first page is there. An AI agent can read it too, to suggest
a view for a workbook or for an idea.

The menu at the top right carries the name of the view you are in; choose another there. All views show the same cells and the same
results. What you change in one is changed in all, and Excel opens the file as before.

## Choose by what you want to know

| You want to | View | The workbook needs |
|---|---|---|
| Enter, format and check cells | **Grid** | Nothing |
| See how far each piece of work is, and move it on | [**Board**](board.md) | A list with a column whose values come back, such as Status |
| Work something out step by step, with notes | [**Notebook**](#notebook-work-down-a-page) | Nothing. It starts empty |
| See what depends on what, or model something that changes over time | [**Model map**](#model-map-blocks-wires-and-time) | Formulas, or nothing |
| Know what happens if a number is different, and which one matters | [**What-if**](#what-if-other-numbers-without-changing-them) | At least one typed number and a formula that depends on it |
| Give the workbook to people who needn't see its cells | [**App**](#app-a-page-for-people-who-use-the-workbook) | Some inputs, results or a table |

Some signs that a view does **not** fit:

- **Board**: every row has a value of its own in every column, or the sheet is a calculation and no list. [More about that](board.md#when-a-board-helps-and-when-not)
- **Notebook**: you have a large sheet of numbers already. Keep it in the grid, and use a Notebook beside it to work something out from it.
- **Model map**: the workbook is a list of typed values. Nothing reads anything, so there are no wires to see.
- **What-if**: the workbook has no result that you care about, or its inputs are texts and dates from a list.
- **App**: only you use the workbook, and you change its formulas as you go.

They go together well. A workbook for a repair shop can have its jobs on a Board, the plan for the year in What-if, and an App where a colleague adds a job.

**Several of one kind.** A workbook can have more than one Board, Notebook, Model map or What-if model, each for another part of the work. The
name at the top left of the view opens the list: go to another one, give this one a name, start a new one or delete it. They are saved in the
workbook. Excel keeps them in the file and doesn't show them. Deleting one leaves the cells as they are, and Undo brings it back.

- Each *What-if* model has its own results, inputs, ranges and targets. The cases are the workbook's scenarios, so every model can use them.
- Each *Board* shows a list that you choose, with its own lanes, cards and figures.
- Each *Model map* has its own places for the blocks. Go to a worksheet or a part of one and press **Open this map here**, and that map begins there from then on.
- Each *Notebook* has its own cells, and keeps its formulas on a worksheet of its own. One Notebook can use the names of another. When you
  delete a Notebook, DNA Calc asks about that worksheet: delete it too, leave it hidden, or unhide it. It says so when formulas elsewhere still read it.

## Grid: cells, as in Excel

DNA Calc opens in it. It has Excel's ribbon and keys. To have menus and toolbars in place of the ribbon, tick **Retro** in the same menu.
[Grid controls and keys](classic-grid.md)

## Board: a list as cards in lanes

Each row of a list is a card, and the cards stand in lanes. Moving a card enters the lane's value in the row. The Board has [a page of its own](board.md): when it helps, how to set one
up, what can be moved, and how to show targets, limits and sums from the rest of the workbook on it.

## Notebook: work down a page

In a notebook you work down a page instead of across a grid: type a formula, see its result under it, and go on with the next.
Open it from the same menu and type `Flights = 4 * 850`. The result shows while you type. Shift+Enter keeps it and opens the next cell, where
`Flights * 2` already works, because the first cell now has a name. Change a number at the top and everything that uses it follows at once.
**+ Text** adds a paragraph between two formulas; `{=Flights}` in it shows the value. If you know Jupyter, the keys are the same: Enter opens a
cell, Esc leaves it, A and B add a cell above or below, M makes it text, D twice deletes it. The panel beside the page lists all of them and has
buttons to insert the rest, such as a slider or a chart. The formulas are kept in the workbook on a hidden worksheet, so Excel can open the
file and calculate it.

**To set one up,** open the Notebook and type. It needs no table and no cells beforehand. Formulas can also read the workbook: `=SUM(Jobs[Value])` works in a Notebook
as in a cell.

**To take it further:** give each step a name, so that the next can use it. Put the numbers that you want to change at the top, with a slider. Add a chart
after the formula that makes its numbers. Start a second Notebook for another question; it can use the names of the first.

## Model map: blocks, wires and time

Here a model is a drawing: each block is a named cell, and a wire runs to each block that reads it. Type `Price = 120`, then
`Revenue = Price * 1000`, and the second block is wired to the first. To model something that changes over time, press **Stock…**: a tank that
starts at 20 and gains `Tap - Leak`. The model then has a clock, and the bar at the top runs it, pauses it, takes one step or goes back to the
start. A condition such as `Level > 30` stops it by itself. The dot on the edge of a block puts its value on the scope, which draws it while the
model runs. **Feedback** lists every loop in the model and says whether it strengthens a change or works against it. When a circle of formulas
has no answer in Excel, it says that too, with ways to solve it. All of it is in ordinary cells, on worksheets you can open. For Excel
the clock is a [small add-in](add-ins.md#models-with-a-clock-in-excel) that comes with DNA Calc for Windows. An empty workbook offers three small models to try.

The Model map also shows a workbook you were given. A large one starts with a block for each worksheet, and a wire where one reads another.
Double-click a worksheet to see its formulas; a formula that was filled down a column is one block, however long the column is. The path at
the top leads back.

**To set one up,** open the Model map. In a workbook with formulas the map is there at once. In an empty one, choose one of the three models or type the
first block.

**To take it further:** open a map at the part of a large workbook that you care for, with **Open this map here**, and give it a name. Put the values that you want to
watch on the scope. Look at **Feedback** when a model grows or swings more than you expect.

## What-if: other numbers, without changing them

Here you see what would happen if a number were different, without changing it. The first page asks what you want to explore: which
results to look at, up to three, and which inputs could be different. DNA Calc finds them in the workbook: the results are formulas that nothing else
reads, the inputs are numbers that formulas read. It ticks a proposal, and a bar beside each input says how much it moves the results you ticked.
Change the ticks or add a cell, and press **Explore**. **Results and inputs…** leads back to this page. The view then shows your model as a table and as a picture, beside each other in a wide window and
otherwise one at a time. A value that you type in the table moves in the picture too, and the other way round.

A row above both lists five questions. Press one, or its number on the keyboard, and the view goes to its answer; the line under the row says
where you are. *What if we do this?* has your cases as columns, and one more column for values to try. *What matters?* has the
inputs in the order of their effect. *What does it take?* asks you for a target and says which value of each input would reach it. *How sure?* says how
far each result may be off. *What is best?* is grey, because Solver isn't built yet. In the table each question has its answer in a sentence.

In the picture each result has a column with one scale from top to bottom. Each input is a row
with a curve on that scale: the bottom of the curve is the result with a low input, the top with a high one. A wide curve means that the
input matters, and the widest stand first. A bend means a limit, and a vertical line means that the input changes nothing at the moment.

Drag a point of a curve, or the slider of an input, and all other curves follow. The worksheet stays as it is until you press **Enter in cells**. **Keep** saves
what you tried as an Excel scenario, and the scenarios that a workbook has already stand at the top of the picture. Type a target under a
result to see at which value each input would reach it; Excel answers this for one input at a time, with Goal Seek. Unless you type a low and a high value
for an input, it moves by a tenth to either side. Choose **Pair** on two inputs to see both at once, as a map.

For *How sure?*, give the inputs that you don't know for certain a low, a most likely and a high value: 1 time in 10 the input is below the low
one, and 1 time in 10 above the high one. DNA Calc keeps them in an ordinary table on a worksheet called Uncertainty, and calculates your workbook 300
times with other values each time. The table then says between which values a result lies 8 times in 10, and how often it reaches the target. In the
picture each of the 50 dots is one possible future. Press one to see which inputs it comes from.

**To set one up,** press **Explore** on the first page. If DNA Calc ticked other cells than you would, change the ticks first: a result is a formula you would
look at last, an input is a number that you, or the world, could change.

**To take it further:** save the cases that you discuss with **Keep**; they are Excel's own scenarios. Make a second What-if model for another question in the same workbook, with its
own results and inputs.

## App: a page for people who use the workbook

An App is a page that belongs to one workbook: fields to fill in and the results, for people who use the model and don't need to see
its cells. You make one with the **App builder** in the same menu.

An App can have several pages. **Add a page** in the App builder gives it a menu under its name. An App can also add rows to a table, like a
questionnaire: under **Tables and charts**, choose **Form that adds rows to** and the table's name. Every column without a formula becomes a
field, and **Submit** puts the row at the bottom of the table.

You can send someone a workbook that opens as its App. In the App builder, under **When someone opens this workbook**, choose **It opens as this
App**, then save the file. DNA Calc then shows the App alone, without worksheets, ribbon or other views. **Show the workbook** in the menu at the top
right brings the rest. If you choose **Ask for a password**, DNA Calc asks for it there; it is the password of Excel's own Protect Workbook. This keeps
people on the App, but it doesn't keep secrets: the formulas are in the file, and Excel shows the worksheets.

**To set one up,** open the **App builder**. It lists the worksheets, and for the one you choose the inputs, results, tables and charts that it found. Press one to put it on the page.

**To take it further:** under **Tables and charts**, a table can be shown as it is, as a form that adds rows, or *as a board*. Put the form on one page
and the board on another, and a colleague can add a job and see where it stands. The board on the page is drawn as the [Board view](board.md) draws that table, with its lanes and figures.

## For an agent

To suggest a view, first look at what the workbook holds: `dnacalc text Book.xlsx`. Then use the table at the top, and say also when the grid is enough.
`dnacalc view list Book.xlsx` prints the boards, maps and What-if models that the workbook keeps. `dnacalc view set` writes one; [the page about the Board](board.md#for-an-agent) has
the form of a board. For the other two, make one in DNA Calc first, print it, and change a copy. A Notebook keeps its formulas on a worksheet
of its own, so it is made in DNA Calc only.

How DNA Calc itself looks, with its buttons, colours and panels, is another subject: [view files](agents.md#views-how-a-workbook-looks).
