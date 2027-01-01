# DNA Calc in a terminal

First version, 24 December 2026. Govert asked for it that day: a terminal spreadsheet as DNA VisiCalc was, but over the skin contract and not over the engine library.

    dnacalc tui [book.xlsx] [--app] [--locale <culture>] [--colors terminal|workbook] [--no-mouse]

It is the second window over `calc-skin`, and the first without a page. So it also shows what the contract still leaves to the page. That list is section 3.

## 1. How it is made

- **`apps/dna-terminal`** is the window. It uses `calc-skin`, `dna-skin-runtime` and `calc-formula-kernel`, and nothing of the engine, the host or Leptos. A rule in `tools/xtask/architecture.json` checks that.
- **`apps/dnacalc/src/tui.rs`** implements its `Host`: the workbook in the same process (`calc_skin_host::WireSession`), and the files. Messages go over the same JSON contract as to a page.
- The commands, their names, conditions and keys come from `apps/dnacalc/data/installation.json`, which the page exports. The terminal can do about 260 of them, and takes some 180 of those from the table that the page uses too (`dna_skin_runtime::edits`). The others are known: the palette lists them as "not in the terminal yet", and a command that waits for something else as "not possible now".
- Rules that the page's drawing code held moved out when this second user came (rule 5 of [RETARGETING](RETARGETING.md)): moving in the grid to `dna_skin_runtime::movement`, references in a formula being typed to `calc_formula_kernel::references`, reading pasted text to `calc_skin::clipboard`.
- `Window::press`, `type_keys` and `screen` drive the window without a terminal. The tests in `apps/dnacalc/src/tui/tests.rs` use them at 80 by 24, with the real host.

## 2. What a person sees

- Excel's keys, where a terminal can send them. `/`, F10 or Alt+Q open every command by name. F1 lists the keys.
- The terminal's own 16 colors, so the sheet follows its theme. A filled cell is drawn reversed in the nearest of them, which a theme keeps readable. Yellow, which light themes do not, gets black text. `--colors workbook` uses the workbook's colors.
- A row is one line. A column is as many characters wide as it is digits wide in the Normal font. A number whose column ends off the screen moves into the part that shows, or gives `›`: half a number would be another number.
- A command that needs a value asks for it on one line or in a short list: a font size, a color, a number format, icon sets, a table's name. The palette lists these commands too.
- A setting that a terminal does not draw, such as zoom, gridlines or margins, is made in the workbook all the same, and the status line says where it shows.
- Copied cells also go to the terminal's clipboard as text (OSC 52), and the terminal's own paste brings text in. Rows end with a line break, the last one too when there are several, so an empty last cell clears the one it is pasted on. The program cannot see who filled the terminal's clipboard: a pasted text equal to the one it gave is taken as the copied cells. Esc ends the copying, so press it before pasting a figure from another program that could be the same. When hidden rows are left out of a copy, the text leaves them out too. Copying and pasting inside the workbook takes the cells whole.
- A rule of the workbook that only warns about an entry, or informs, shows its message first: Enter keeps the entry, Esc goes back to it.
- A cell that DNA Calc cannot calculate shows `refused`, or `?` in a narrow column, and the status line has the reason.
- A hidden worksheet that is active has a tab with "(hidden)". Going to a hidden row or column, by Go To or Find, says that it is hidden. Go To does not go to a hidden worksheet, as in Excel, and says which one to unhide.
- Saving waits up to 30 seconds for a calculation that is not finished, and then says what is missing.
- Macros do not run.

### The workbook's App

`dnacalc tui book.xlsx --app` shows the workbook's App by itself, as a small program of inputs and results. Inside the terminal, "Show App" in the palette does it, and Esc goes back to the sheet. A workbook whose author suggests the App opens on it. It reads the same `dna.page/1` document as the App view (`apps/dna-terminal/src/app.rs`), so an App made in the window works here as it is. While an input is open, Ctrl+Z and Ctrl+Y undo and redo what is being typed in it; they reach the workbook's history once the input is closed.

- Shown: stacks, rows, grids, sections, tabs, inputs, results, prose with values in it, tables and notebook excerpts. Columns stand side by side where each gets 30 characters, and otherwise below one another.
- Typing goes into the input that has the focus. Enter, Tab and the arrows enter it, and a field left as it was writes nothing. A page that waits for Apply marks what is typed with a star and enters all of it as one step of the undo list. What is typed stays when you look at the sheet or at another tab, and two fields for the same cell show the same text. Closing asks about it.
- A field whose cell has a list of allowed values offers that list. A table shows 200 rows, and "more" below it doubles that, up to 6,400.
- A number that does not fit its place becomes number signs, never a part of the number.
- All values of the page come from one question (`ConsistentBindings`), so they belong to one calculation.
- Not shown yet: charts, scenarios, the clock, macro buttons (they say so in their place), the App's baseline and its report.

What the App format lacks for a terminal, found with this trial:

1. **A chart is a picture.** `ChartImageOf` gives an image. A terminal could draw simple bars and lines if the contract gave the series, their names and their values.
2. **An input has no kind of its own.** The page finds a slider, a list or a checkbox by a form control that is linked to the cell. An App made for a terminal has no such control; the terminal offers a list in the cell's validation rule by asking for it separately. *Proposal:* the contract's `input_editor` also answers from a validation list, a whole-number range and a logical value. Both windows would gain.
3. **Labels and units.** A field has a label, and nothing for a unit or a line of help. The input message of the validation rule could serve for the help.
4. **Size.** A grid has a number of columns for a page. The document can't say what matters most when only 24 lines show. Sections that start folded help. Order does the rest.
5. **The way in.** The program's name, whether the sheet can be reached and which arguments fill the inputs (`--rate 4.5%`) are not in the document. The last one needs a stable name for each input, which [The App as a calculation](APP_AS_CALCULATION.md) also asks for.

## 3. Where the contract leaves a window without a page on its own

The order is by how much a second window has to write again.

1. **What a command does.** The catalogue exports a command's name, condition and keys, but not what it does. For every command that is one change to the workbook or one setting of a sheet, `dna_skin_runtime::edits` now says it, for the page and the terminal alike. A rule is a plain function: it gets the selection, the command's argument and the sheet's geometry, and answers with a change, an operation, nothing, or the name of the command that asks the person something first (`Edit::Ask`). It never asks itself, because each window asks in its own way. Beside it stand the tables of what Go To Special selects, what the paste commands paste, when a merge asks, and AutoSum's functions. A new command of this kind goes there, and both windows have it: a test in `dna-grid` (`shared_commands.rs`) refuses one that is written into the page.

   Still in the page, on purpose: PivotTables, charts, shapes and sparklines (they need the object that is selected, and the terminal draws few of them), page breaks and AutoFit (they need measured sizes), sorting and deleting a sheet (they ask the workbook something, then the person), moving in the grid, showing notes, drags, and what a dialog's OK does (point 4).
2. **The number formats of the format keys.** Done: they are in that table, with the steps of Increase and Decrease Decimal in `dna_skin_runtime::number_format`.
3. **AutoSum.** `dna_skin_runtime::totals` says which cells a total covers, given the cells beside it. Each window still asks for those cells itself.
4. **Dialogs.** The contract carries the edits a dialog makes, but not the dialog: its fields, choices and conditions are CalcForms descriptions in `dna-kit`. A window in characters can't show them. So Format Cells, Page Setup, Data Validation and the others are missing. *Proposal:* `dna-forms::Form` is already plain data. A character painter for it would bring many dialogs at once. Try it on one before deciding.
5. **Widths and heights are pixels.** Column widths come in pixels and row heights in points, for a screen. The terminal divides by `default_digit_px`. It works, but AutoFit measures with a page's fonts, so a column that fits there can be a character short here. The terminal then lets a number take the space between columns before it shows `####`.
6. **Fitting General numbers.** A General number is shortened to its column by the window (`calc_skin::narrow_general`, with the window's own measure). That is right for a page and works here. A window that does not know it shows too many digits. It should stand in the contract's guide.
7. **Wrapped text and tall rows.** The contract gives a cell's text and the row's height. Where lines break is the page's. The terminal shows the first part on one line.
8. **Text that runs over from the left.** A long text that starts left of the screen is not among the asked cells. The page asks for more columns. The terminal does not, and leaves the place empty. *Proposal:* let the answer to `Cells` name the text that enters from the left of its area.
9. **What is not a cell.** Charts, pictures, shapes, controls, data bars and icon sets come as drawing data for a page. The terminal shows none of them, and does not say where one lies. Sparklines and checkboxes come as values, so it draws them.
10. **The ribbon.** Its profile is plain data, but it is of no use at this size. The palette stands in for it. The palette lists the commands in the order of their names, because the catalogue doesn't say which are used most.
11. **Where the file is.** The contract saves by handing over bytes with a "(copy)" name. The place on disk, saving in place and "unsaved" belong to `SkinHost`, outside the contract. The desktop app and the terminal each write that part.
12. **`installation.json` is the page's.** A test in `dna-shell` writes it, and it is data of `dnacalc`. A window that isn't started by `dnacalc` has no other way to the catalogue.
13. **The commands name views.** A condition such as `view:classic` holds for a view, so the terminal says that it is Classic. It has none of Classic's lists and menus. The keys of those (`component:` conditions, which `When::parse` refuses) are left out.

## 4. What a terminal can't do

Some terminals have the Kitty keyboard protocol: Alacritty, Ghostty, Kitty, Foot, and WezTerm when it is switched on. On Linux and Mac, in one without it, these do not arrive as they are: Ctrl with Shift and a letter, Ctrl with a digit, Ctrl+Enter and Shift+Enter. Ctrl+I is Tab and Ctrl+[ is Esc. The palette reaches those commands. On Windows the console tells all of them apart. The window asks the terminal for the protocol and uses it where it can.

## 5. Not there yet

- Vim-style keys, as a choice.
- Pointing at cells of another sheet in a formula, and completing function names.
- Adding separate areas to a selection.
- A choice of dialogs, by point 4 above.
- More than one workbook at a time.
