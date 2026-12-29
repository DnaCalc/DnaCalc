# Mini-Apps: a workbook that opens as an App

Design, 29 December 2026. Step 1 is built.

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
2. Several Apps in a workbook, a start that asks for fields and results, editing on the page itself.
3. Calculator or form, and stable names for fields and results.
4. The web folder, with `dnacalc publish`.
5. The single HTML file, then a smaller player for it.
6. Links that carry values, pages that we host, the compiled calculation.
