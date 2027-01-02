# The UI model: what the parts of the screen are called

This page names what DNA Calc paints, from the window down to the engine. Use the plain names in the product, in help and in conversation. The code names stay where they are because public documents use some of them.

The interactive explorer shows the same model on pictures of the running application: see [docs/guide/ui-explorer](../../guide/ui-explorer/README.md).

## The levels

Each level uses only the one below it.

| Level | Plain name | What it decides | Written as |
|---|---|---|---|
| 1 | **Arrangement** | Which views a window offers, in what order, which opens first, and which tools stand beside them | `dna.arrangement/1`, a file |
| 2 | **View** | One way to work with the whole workbook, which can hold several of one view, each with a name and its own choice of cells: Classic, Inspector, Notebook, Model map, App, App builder, or a Custom view | a Rust crate that implements `View`, or a `dna.view/1` file |
| 3 | **Region** | A place in the window that holds something: title bar, command bar, formula bar row, work area, side panels, sheet tabs, status bar | `Region` and `ViewLayout`; `chrome`, `stage`, `dock` in a view file |
| 4 | **Block** | A reusable part that fills a region: the worksheet grid, the ribbon, the formula bar, a chart, an input | `BlockSpec`; `block` or `component` in a file |
| 5 | **Place** | One spot where a person can start a command: a ribbon button, a menu entry, a Quick Access Toolbar button, a key | `CommandNode`; a key binding in the keymap |
| 6 | **Command** | One named thing the application can do, with its condition and its state | `CommandSpec`, an id such as `grid.bold` |
| 7 | **Message** | What the page asks of the host when a command runs | `WorkbookRequest`: `Commit` with model changes, `Run` with an operation, `Ask` with a query |
| 8 | **Host and engine** | The workbook, its one selection, its one undo history, and calculation | `calc-host`, `calc-engine` |

Two things lie across the levels and hold no parts of their own:

- A **look** (`dna.skin/1`, "skin" in the code) sets colors, spacing, keys and panel places. It adds no command and no block.
- A **page** (`dna.page/1`) is a tree of blocks bound to cells. App shows pages, and a side panel can show one.

## The parts of the window

| Plain name | Code name | What it is for | What it is not |
|---|---|---|---|
| Title bar | Mast | DNA Calc's sign and name, File (where the view has no ribbon), the Quick Access Toolbar, the workbook's name and state, the view menu, search, help (where the view has no Help tab or menu), and at the end the place of the one AI icon | A place for a view's own commands |
| Quick Access Toolbar | `qat` | The person's own few commands, the same in every built-in view. Save, Undo and Redo until they change it | A second ribbon |
| View menu | `view-menu` | Which view is in the work area, a second view beside it, the panels, the look, and the list of views | A list of commands that change the workbook |
| Command bar | Deck | The commands of the view in the work area. Classic has the ribbon. The other built-in views have only commands of their own here (`ViewLayout::contributions`), and no row at all without them | A second home for Save and Undo |
| Formula bar row | Bridge | The Name Box and the formula bar | |
| Work area | Stage | The view itself | |
| Second view | Companion | Another view of the same workbook and the same selection, beside the work area | A second workbook window |
| Side panels | Dock | Tools and pages that stay open beside any view, on the right or below | |
| Sheet tabs | `sheet-tabs` | The worksheets | |
| Status bar | Strip | What the application is doing and the way to act on it (press **Calculate** while formulas wait), figures about the selection, display mode and zoom | |
| File page, Workshop | `file-page`, `workshop` (`full_page.rs`) | Pages over the whole window, left with Esc: the workbook as a file, and what the person writes macros and add-ins in | A view: neither shows the sheet |
| Dialogs and menus | Overlay | What stands above everything until it is answered or closed | |

## Rules that keep it clear

1. **One place per command on a view's bars.** The ribbon has a command, or the toolbar has it. The Quick Access Toolbar and keys are the person's shortcuts to it, as in Excel.
   The ribbon shows what works. What is planned, with a tracker item of its own, is greyed: its tip says that it isn't built yet, and a right click offers "Tell us about this". Everything else of Excel's ribbon is hidden, also a whole tab such as Automate, and keeps its Office name for add-ins and imported settings (`missing` in `excel-365-win-en-us.ribbon.json`).
   A view with nothing in it yet may offer its ways to start in the work area, and a panel holds its own buttons while it stands beside another view.
2. **Save, Undo and Redo are in the title bar**, because they act on the workbook and not on a view.
3. **The view menu changes what you see, never the workbook.** It is a thing of its own, with a picture of each view (Govert, 2 January 2027: "an identity separate from navigation and help"). The search box finds places, commands and help, and has no list of views.
4. **All places run the same command.** A button, a key, a menu entry, the search box and an agent give the same command id with the same condition. A place never has a handler of its own.
5. **Every edit is one batch** that the host previews and commits. That gives one undo step, whichever view it came from.

## The menus of a view that is not the grid

Govert, 28 December 2026: "We need a bit [of a] principles approach to the menu in these other views." Every button on the screen answers one question: what does it act on? That decides its place, and a button with no answer goes.

| It acts on | It stands | In every view |
|---|---|---|
| The workbook or the window: File, Save, Undo, Redo, Run macro (only in a workbook with macros), the view menu, Go to, Help (not where the ribbon or a menu has it) | In the title bar | The same place |
| What this view shows: a new cell of the Notebook, the lanes of the Board, the time of the Model map | In one row directly above it. The view draws the row where it changes with what is shown; else it names the commands and the window draws them. Never both | Its own, and no row when it has none |
| One thing on the screen: a card, a block, a cell | On that thing, in its right-click menu and on a key | Its own |
| A state that wants an answer: formulas that wait, macros that are off, a proposal | In the status bar, on the words that tell it, and only while it lasts | The same place |

1. **No button for what happens by itself.** DNA Calc calculates after each entry, so Calculate is no standing button. With manual calculation the status bar says **Calculate** when formulas wait, and a press on the word calculates, as in Excel. F9 always works.
2. **Nothing twice.** What the view menu does (the grid beside a view) has no button in a view.
3. **Everything else is found by name** with Go to (Alt+Q), which also tells its key.
4. **The grid is the exception, on purpose.** Its ribbon is Excel's, with File and Calculate Now where Excel has them. A view document (`dna.view/1`) brings bars of its own.

Before adding a button to a view, find its row in the table. If it fits none, it is not a button of that view.

What every view must keep to, and where we differ from Excel on purpose, is in [UI_RULES.md](UI_RULES.md).

## What was cleaned up on 2026-12-23

- Undo, Redo and Save were in the title bar and again beside the ribbon. The second row is gone.
- The row beside the ribbon also held panel, look and view buttons. They are in the view menu now, once each.
- "Arrange views…" is "Manage views…". In Excel "arrange" means placing windows side by side.
- "Second view" is "Open beside Classic" (or whichever view is in the work area).
- The Details pane is gone. It repeated the Name Box and the formula bar.
- The ribbon folds with the arrow at its right end and with Ctrl+F1, as in Excel.
- Notebook, Model map and Inspector drew a row of buttons inside the work area as well as on the window's toolbar. Since 28 December the Notebook's stand on the window's row, and the Model map and the Board have theirs in the work area only.

## What still overlaps

These are known and not wrong enough to change without a decision.

- **"Grid companion"** in Model map (Ctrl+Alt+0, no button) draws a small worksheet inside the map. "Side by side with" in the view menu does nearly the same with the real grid.
- **A person's changed version of the Notebook or the Model map** is a view document, so File and the Quick Access Toolbar are not around it unless its text names them.
- **The word "page"** means an App page (`dna.page/1`), the File page, and a panel that shows a page. In the product, say "App page", "File page" and "panel".
- **"Skin" and "look".** The file format says skin, and earlier plans use skin for a whole view. The product says "colors" and "view".
- **"Tool" and "panel".** Both open at the side. A tool keeps its own place, and a panel can move between the right and the bottom. The view menu lists them together because a person has no need of the difference.
