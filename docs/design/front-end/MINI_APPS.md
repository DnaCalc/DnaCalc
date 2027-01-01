# Mini-Apps: a workbook that opens as an App

Design, 29 December 2026. Steps 1 and 2 are built.

A mini-App is an ordinary Excel workbook with three things in it: an App page (`dna.page/1`), a note that says *open as this App* (an
arrangement with the App alone, in the workbook's own `arrangement` document), and, if the maker wants it, Excel's Protect Workbook
password. There is no new file type and no second copy of the model. Excel opens it as the workbook it is and keeps both notes.

An App has no code of its own. Every number it shows is a cell or a defined name, so whatever carries a mini-App (a file, a web page, a
bundle) the workbook inside is the same file.

## From start to finish

**Making it.** In the App builder, *When someone opens this workbook* has three choices: as usual, as usual with the App offered, or as this
App. For the third, *Ask for a password* opens Protect Workbook. The maker's own window stays as it is.

**Opening it.** DNA Calc shows the App at once, without a question: the title bar with the App's name, Save, Undo and a menu, and no sheet
tabs, ribbon, formula bar or other views. That is safe, because it gives the file no rights. Macros still wait for the person, the person's
settings stay as they are, and the way out is in the menu. An installation that holds its own arrangement keeps it.

**Working in it.** A change goes to the cell behind the field, with the checks that cell has, and Undo takes it back. Saving saves the
workbook, so an App is also a form that people fill in and send back. Later a maker can say that an App is a calculator: then what people
type stays out of the file, and closing asks nothing.

**Looking inside.** *Show the workbook* opens the Grid and all views in the same window. *Show only the App* goes back.

## Pages

A workbook has one App, and an App can have several pages. With a second page it gets a menu under its name: a row of page names, and one
list on a phone. All pages show the same workbook, so what is entered on one page counts on every other at once.

- A page is made, named, moved and removed in the App builder, and a part can move to another page. The builder shows one page at a time, the
  same one as the App. Removing the last page but one takes the menu away.
- *Add a button that goes to* puts a button for another page on this one. It follows the page when its name changes. Ctrl+Page Down and
  Ctrl+Page Up go to the next and the previous page, as they do between worksheets.
- *Reset* and *Print* are for the page that shows. *Compare from here*, scenarios and *Apply inputs* are for the whole App.
- Which page shows belongs to the window. An App opens at its first page. A link or a command line that names a page is not built; a
  published web page can have it as `#page=Schedule`.

In the file this is the App page as before, with `tabs` as its root (`dna.page/1`), so an older DNA Calc also shows the pages.

## When the worksheet changes

A field, a result or a list on a page stays with its cells: rows, columns and cells can be inserted, deleted or moved around them, and the
worksheet or the table can get another name. Only when the cells themselves are deleted does the field say *Source missing*, until Undo or
another choice.

## A form that adds a row to a list

An App can hold an **entry form** for a table of the workbook, as a questionnaire fills a sheet. It has a field for each column, and *Submit*
puts the row at the bottom of the table.

- The columns come from the table. A column with a formula has no field: the new row calculates it. A list of allowed values gives a list to
  choose from, a checkbox a checkbox. The input message of the data validation stands under its field.
- A field must be filled in when its column has data validation without *Ignore blank*. An entry that the validation refuses stays in its
  field with the reason, and no row is added.
- The row is one step for Undo. A table takes in the empty row under it. With a total row, or something else under it, it makes room first.
  A table on a protected worksheet takes no new row, as in Excel.
- A new row takes the formulas, formats and rules of the row above it.
- What is typed and not submitted stays while the person looks at another page or another workbook, and is not saved. Before the
  workbook is closed, DNA Calc says that something was not submitted.

The rows are in the workbook, so this is for one person at a time, or for a file that goes round. Many people who fill in one list need a
place where the workbook lives, which is the hosted service. The form then stays as it is, and only where Submit sends the row changes
(`send` in `apps/dna-kit/src/page/entry.rs`).

| The workbook has | *Show the workbook* in DNA Calc | In Excel |
|---|---|---|
| no protection | opens at once | opens as usual |
| Protect Workbook without a password | opens at once; worksheets can't be added, hidden or shown | the same |
| Protect Workbook with a password | asks for the password, and the protection stays | opens, but hidden worksheets stay hidden |
| a password to open the file | nothing opens without it | the same |

**It keeps people on the App; it does not keep secrets.** The formulas are in the file. Whoever must keep them secret should not send the
workbook, but run the App on a server that takes the App's fields and gives its results and refuses everything else. `dnacalc serve`
calculates on a server today and does not refuse the rest yet.

## In the code

- `apps/dna-kit/src/arrange/mini_app.rs` decides once for each workbook, when its presentation arrives, whether the window shows the App
  alone. It does not follow later changes, so the maker's window does not jump.
- `PageRenderer` draws the menu of pages; `apps/dna-view-app/src/pages.rs` holds which page shows and the page commands. The blocks are
  `page-link` and `entry-form`.
- A table on a page is bound to the table by its name, so it also shows the rows that are added later. An App page made before
  29 December holds the table's range: take the table off the page and add it again.
- The password is checked with `Operation::CheckStructurePassword` (contract 1.119), which changes nothing.
- `PageRenderer` puts what a person sets beside what follows from it, for a page that is a plain list with both. A page with a layout of
  its own keeps it, and so does a printed one.

## Beyond the file

**A web page.** `dnacalc publish Loan.xlsx --to folder` would write DNA Calc's page, the workbook and the settings file that already holds
an installation to its App (`dnacalc-deployment.json`). Any server of plain files can carry it. Each visitor's browser calculates, and
nothing they type is sent anywhere. The folder holds the engine it was published with, so an update does not change last year's answers.
With stable names for fields, a link can carry values (`…/loan#Rate=9%`).

**One HTML file that works offline** is the bundle to build, rather than an exe. It holds the workbook, the engine and the App, about 40 MB
with today's page, and needs a browser and nothing else. Tried in Chromium from `file://` on 29 December: a classic worker from a blob,
WebAssembly unpacked from gzip, `localStorage` and IndexedDB work; a module worker from a blob and OPFS do not, so the page needs a second
way to start its worker. A whole DNA Calc has not run from one file yet.

**A folder with the program** is for Apps that need Windows add-ins. The workbook stands beside the program and is never put into it: data
added to a signed program breaks its signature, and every App would be a new, unknown program.

**A compiled calculation** comes last, for programmers: [APP_AS_CALCULATION.md](APP_AS_CALCULATION.md).

## Order

1. The mini-App in a file, and the look of the App and its builder. Built.
2. Several pages with a menu, and a form that adds a row to a list. Built.
3. A start that asks for fields and results, editing on the page itself.
4. Calculator or form, and stable names for fields and results.
5. The web folder, with `dnacalc publish`.
6. The single HTML file, then a smaller player for it.
7. Links that carry values, pages that we host, the compiled calculation.
