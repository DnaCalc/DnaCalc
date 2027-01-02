# What is new in DNA Calc if you know Excel

DNA Calc opens your Excel workbooks, calculates them with its own engine and saves them as Excel files. The grid, the ribbon, the formulas
and most keys are the ones you know. This page introduces the few things that Excel does not have, or that work differently. Each one
has a sentence here and a page of its own where it needs one.

## Before you open your own workbooks

**Macro security.** DNA Calc does not run a workbook's macros until you allow it, for that workbook. There are three levels: Off, which is where you start;
Guarded, where macros work on the workbook but cannot reach your files or other programs; and Unguarded, where they can do anything you
can, as in Excel. [Macros in DNA Calc](macros.md)

**Add-ins.** Add-ins written in VBA load everywhere. Other kinds depend on where you run DNA Calc, because many Excel add-ins are Windows
programs. [Add-ins in DNA Calc](add-ins.md)

**The Workshop.** Excel has a Visual Basic window of its own. DNA Calc opens macros in a code editor on your computer instead, and the Workshop is
the page where you choose it. **Alt+F11** opens it the first time, unless DNA Calc IDE came with your DNA Calc: then macros open there and you need
no choice. Projects of your own add-ins open from the Workshop too. [The Workshop](workshop.md)

**A formula that DNA Calc cannot calculate.** Some parts of Excel are still missing. Where a formula needs one, DNA Calc does not guess: it
refuses the formula and says what is missing. We call that a refusal. It never appears as an ordinary number.

**Tell us what's missing.** When a macro uses a part of Excel that DNA Calc does not have yet, the **Macros** panel says which part, and
**Tell us about this…** opens a short report. For anything else, choose **File**, **Options**, **Tell us what's missing…**. The box shows the
whole text that would go to dnacalc.com. Nothing is sent until you press **Submit**, and your workbook is never part of it. You need no
account. Add your email address only if you want a reply; DNA Calc remembers the address on your computer only if you tick the box for it.

Something went wrong? Tick **Add what I was doing** in the same box. DNA Calc then shows the view you are in and its last message, and you can
take out any line before you send it. It knows no more than that unless you also tick **Keep my next steps for a report, until DNA Calc closes**. From then on
it keeps your last 20 steps, such as "Entered a formula" or "Sort", in memory only. Do again what went wrong, and open the box to add them.
While this is on, a small amber **(i)** stands at the end of the status bar. It shows the steps, and there you can forget them or stop.
A step never holds what you typed, or the name of a file, a sheet or a macro.

**Saving in the browser.** The workbook stays on your computer. A web page cannot write to your folders, so Save As downloads a new copy, and
you will find it with your other downloads.

## Other ways to look at a workbook

**Views.** The grid is one way to look at a workbook, and DNA Calc has others. The menu at the top right carries the name of the view you are
in; choose another there. Every view shows the same workbook, and what you change in one is changed in all.

| View | What it is for |
|---|---|
| **Grid** | Excel's grid, ribbon and keys. DNA Calc opens in it. |
| **Board** | The rows of a list as cards in lanes, for example one lane for each status. |
| **Notebook** | Formulas one below the other, each with its result under it, and room for text. It works with the keys of Jupyter. |
| **Model map** | A model as blocks and wires: named cells, and which formula uses which. It can run through time and draw what happens. |
| **What-if** | How the results of a workbook follow its inputs, and its scenarios side by side, in one picture. |

**Where the buttons are.** What belongs to the workbook is in the title bar in every view: **File**, Save, Undo, Redo and the view menu. The grid
is the exception: there **File** is the first tab of the ribbon, as in Excel. In the other views the row below has only buttons for what that view
shows. There is no Calculate button, because DNA Calc calculates after each entry. If a workbook is set to calculate manually, the status bar at the bottom says
**Calculate** when formulas are waiting: press the word, or F9. To find any other command, press Alt+Q and type its name.

**Several of one kind.** A workbook can have more than one Board, Notebook, Model map or What-if model, each for another part of the work. The
name at the top left of the view opens the list: go to another one, give this one a name, start a new one or delete it. They are saved in the
workbook. Excel keeps them in the file and doesn't show them. Deleting one leaves the cells as they are, and Undo brings it back.

- Each *What-if* model has its own results, inputs, ranges and targets. The cases are the workbook's scenarios, so every model can use them.
- Each *Board* shows a list that you choose, with its own lanes and card fields.
- Each *Model map* has its own places for the blocks. Go to a worksheet or a part of one and press **Open this map here**, and that map begins there from then on.
- Each *Notebook* has its own cells, and keeps its formulas on a worksheet of its own. One Notebook can use the names of another. When you
  delete a Notebook, DNA Calc asks about that worksheet: delete it too, leave it hidden, or unhide it. It says so when formulas elsewhere still read it.

**The grid without a ribbon.** If you prefer the menus and toolbars that Excel had before the ribbon, open the same menu in the grid and tick
**Retro**. It is off at first. DNA Calc remembers your choice for the next time; click it again to have the
ribbon back.

**The Board.** Each row of a list is a card, and the cards stand in lanes. A list of jobs with a Status column shows one lane for each status.
Drag a card to another lane, or press Ctrl with the left or right arrow, and the new status is entered in the row's cell. **+ Card** at the end
of a lane adds a row. The list needs no table: headers in one row and the rows under it are enough. In an empty workbook the Board offers three
boards to start with, or lanes with names of your own. Each is an ordinary Excel table.

A long list works the same way. The Board shows how many rows each lane has and the first 20 cards; **Show more** brings the next. When no column
is an obvious choice for the lanes, the Board starts with an overview of what each column holds, and you choose. **Columns** opens that
overview at any time, and a click on a value there leaves only its rows. **Across** divides the lanes by a second column, for example by owner;
**Total** adds up a column for each lane. **Card** says which fields a card shows, and its title. These choices are kept in the workbook. Double-click a card
to see all its fields in the Row panel.

**The Notebook.** In a notebook you work down a page instead of across a grid: type a formula, see its result under it, and go on with the next.
Open it from the same menu and type `Flights = 4 * 850`. The result shows while you type. Shift+Enter keeps it and opens the next cell, where
`Flights * 2` already works, because the first cell now has a name. Change a number at the top and everything that uses it follows at once.
**+ Text** adds a paragraph between two formulas; `{=Flights}` in it shows the value. If you know Jupyter, the keys are the same: Enter opens a
cell, Esc leaves it, A and B add a cell above or below, M makes it text, D twice deletes it. The panel beside the page lists all of them and has
buttons to insert the rest, such as a slider or a chart. The formulas are kept in the workbook on a hidden worksheet, so Excel can open the
file and calculate it.

**The Model map.** Here a model is a drawing: each block is a named cell, and a wire runs to each block that reads it. Type `Price = 120`, then
`Revenue = Price * 1000`, and the second block is wired to the first. To model something that changes over time, press **Stock…**: a tank that
starts at 20 and gains `Tap - Leak`. The model then has a clock, and the bar at the top runs it, pauses it, takes one step or goes back to the
start. A condition such as `Level > 30` stops it by itself. The dot on the edge of a block puts its value on the scope, which draws it while the
model runs. **Feedback** lists every loop in the model and says whether it strengthens a change or works against it. When a circle of formulas
has no answer in Excel, it says that too, with ways to solve it. All of it is in ordinary cells, on worksheets you can open. For Excel
the clock is a [small add-in](add-ins.md#models-with-a-clock-in-excel) that comes with DNA Calc for Windows. An empty workbook offers three small models to try.

The Model map also shows a workbook you were given. A large one starts with a block for each worksheet, and a wire where one reads another.
Double-click a worksheet to see its formulas; a formula that was filled down a column is one block, however long the column is. The path at
the top leads back.

**What-if.** Here you see what would happen if a number were different, without changing it. The first page asks what you want to explore: which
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

**Apps.** An App is a page that belongs to one workbook: fields to fill in and the results, for people who use the model and don't need to see
its cells. You make one with the **App builder** in the same menu.

An App can have several pages. **Add a page** in the App builder gives it a menu under its name. An App can also add rows to a table, like a
questionnaire: under **Tables and charts**, choose **Form that adds rows to** and the table's name. Every column without a formula becomes a
field, and **Submit** puts the row at the bottom of the table.

You can send someone a workbook that opens as its App. In the App builder, under **When someone opens this workbook**, choose **It opens as this
App**, then save the file. DNA Calc then shows the App alone, without worksheets, ribbon or other views. **Show the workbook** in the menu at the top
right brings the rest. If you choose **Ask for a password**, DNA Calc asks for it there; it is the password of Excel's own Protect Workbook. This keeps
people on the App, but it doesn't keep secrets: the formulas are in the file, and Excel shows the worksheets.

**Panels.** A panel stands beside the view you are in. **Inspector** follows a number back to the cells it came from. You find them all under
**Panels** in the same menu.

**Customize.** The last entry of the same menu opens a panel with what you can change: the colors, the buttons at the top left, the tabs of the
ribbon and the bars. Each change shows at once and stays. **Undo customization** at the end of the panel takes all of them back. You can also
give the view you are in a new name with **Make it**: that makes a view of your own, which you can change while the first one stays as it was. A
right click on the ribbon opens the same panel.

**Formula Explorer.** A page for one formula. It shows the answer, each step on the way and the functions it uses, and it needs no workbook.
[Try it in the browser](https://dnacalc.com/onecalc/)

**Your own agent.** DNA Calc calls no AI service. If you use an AI agent, you can let it into the workbook you have open. It proposes changes,
and you accept or dismiss them. [Your own agent in a workbook](your-own-agent.md). An agent can also work on workbook files, macros and views from the command
line. [What an AI agent can use](agents.md)

## Small things you may meet

**Find anything.** Alt+Q, or the magnifier at the top right, opens a box over the sheet. Before you type, it has what belongs to the selected cell (such
as the help page of its function), the other sheets and the names, and how the workbook calculates. Type a cell, a name, a command, a
function or a word such as `macros`. The arrow keys choose, Enter goes there, and Escape closes the box. Help pages open in your browser.

**Help while you type a formula.** A small card under the formula shows the function's arguments, says what the one you are typing is for and
links to more help. For Excel's own functions the link goes to our [Excel Functions Handbook](https://handbook.dnacalc.com/catalogue/index.html). Functions from add-ins, from VBA and from
names that hold a LAMBDA get the same card, with the words their author gave them. [How to describe your own functions](add-ins.md#help-for-your-own-functions)

**Small form.** Ctrl+Shift+F1 hides the ribbon and the bars, so that only the cells and the formula bar are left. The same keys bring them back.

**Processor.** Some functions, such as LN and TAN, can give results in Excel that are 1 ULP apart on a computer with an Intel processor and one with
an AMD processor. An ULP, a unit in the last place, is the step from one number that a cell can hold to the next. The two results look the same
at 15 digits, but such a difference can grow in later formulas or change what an IF decides. DNA Calc can calculate as either: **File**,
**Options**, **Compatibility…**, on the **Calculation** tab. Choose the one whose results you need to reproduce.

**Excel version.** Microsoft now and then changes what a function gives. `=DATE(10000,0,31)`, for example, is 31 December 9999 up to version 2609 of
Excel and `#NUM!` from version 2610 on. DNA Calc gives the results of the newest version it knows. To reproduce those of an older one, choose it in
the same place, from 2606 on. In Excel, **File**, **Account** shows which version it is. We know of two such changes so far, in DATE and FIELDVALUE,
and add others as we find them.

**The amber (i).** A small amber (i) on the corner of the font box means that your computer doesn't have the cell's font, and that you see
another in its place. Point at it, and a card says which one and lets you choose. All such choices are together under **File**,
**Options**, **Compatibility…**. [Where DNA Calc differs from Excel](compatibility.md) has this and
the functions that are missing.

**Updates.** DNA Calc on your computer looks for a newer version of itself when it starts and every few hours, and fetches it while you work.
When it is ready, a button **Update ready** stands in the title bar. The button shows what is new, and you choose: *Restart now* closes DNA Calc and
opens your workbooks again in the new version, *When I close DNA Calc* installs it later, and with *Later* everything stays as it is. Nothing is
installed until you say so, and you are asked about unsaved changes as always. DNA Calc sends nothing about you or your workbooks when it looks.
To look at once, or to switch looking off, choose **File**, **Options**, **Updates…**. Not every DNA Calc updates itself: one that your
computer's administrator or a Linux package manager installed only tells you that there is a new version.

**`dnacalc`.** A program without a window, for scripts and for the terminal. It recalculates a workbook, compares the results with the values
Excel saved, and reads or changes cells. `dnacalc tui book.xlsx` opens a workbook inside a terminal.

## More help

- [Macros in DNA Calc](macros.md)
- [Add-ins in DNA Calc](add-ins.md)
- [Where DNA Calc differs from Excel](compatibility.md)
- [Where Excel's answer can change and DNA Calc's stays the same](steady-answers.md)
- [Your own agent in a workbook](your-own-agent.md)
- [What an AI agent can use](agents.md)
