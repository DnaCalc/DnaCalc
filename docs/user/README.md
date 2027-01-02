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

**Which one for what.** [Which view for what](views.md) says when each view helps and when it doesn't, how to set one up, and how to take it further. The
[Board](board.md) has a page of its own. A workbook can have several of each; they are saved in it, and Excel keeps them in the file without showing them.

**The grid without a ribbon.** If you prefer the menus and toolbars that Excel had before the ribbon, open the same menu in the grid and tick
**Retro**. It is off at first. DNA Calc remembers your choice for the next time; click it again to have the
ribbon back.

**Apps.** An App is a page that belongs to one workbook: fields to fill in and the results, for people who use the model and don't need to see
its cells. You make one with the **App builder** in the same menu, and a workbook can open as its App. [How to make one](views.md#app-a-page-for-people-who-use-the-workbook)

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

- [Which view for what](views.md)
- [The Board: a list as cards in lanes](board.md)
- [Macros in DNA Calc](macros.md)
- [Add-ins in DNA Calc](add-ins.md)
- [Where DNA Calc differs from Excel](compatibility.md)
- [Where Excel's answer can change and DNA Calc's stays the same](steady-answers.md)
- [Your own agent in a workbook](your-own-agent.md)
- [What an AI agent can use](agents.md)
