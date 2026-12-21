# DNA Calc UI plan (2026-12-21)

This plan covers the page that every view shares, for desktop (WebView2), the browser and `dnacalc serve`. The detailed contract stays in [SKIN_ARCHITECTURE.md](SKIN_ARCHITECTURE.md). This plan says what to build next and in what order.

## What the owner's testing and a walk through every view found (2026-12-21)

A Classic build of master at 2cf561047 ran in the browser. Each view was used from a new workbook.

**Classic**
- **Grid and editing**
  - The in-cell editor draws the text one cell to the right of the caret. You type at the caret, but the text appears elsewhere.
  - Fast typing drops keys or sends them to the next cell, for example `1 Enter 2 Enter =a1+a2 Enter` typed at speed. The same keys typed slowly work.
  - Text that arrives without a key press (IME, dictation, the emoji panel) is lost in Ready mode.
  - The grid draws a block of 36 rows by 18 columns. The wheel stops at the block's edge, so scrolling stops at row 36.
  - Row and column resizing has a 5 px target and no live preview.
- **Sheets**
  - There is no + button for a new sheet; the only route is Shift+F11.
  - The sheet tab menu has only Rename.
- **Chrome and look**
  - The command row shows 15 commands that accumulated as features landed, out of about 277 registered. 99 Excel key tips are already wired to commands.
  - Opening a file is a raw browser file input in the command row. There is no File backstage.
  - The "Unsaved edits recovered" bar stays across every view until you act on it.
  - Buttons are unstyled browser buttons. The status bar shows only the mode and the zoom.
- **What works:** the cell right-click menu (it matches Excel's) and the F2 caret, when keys come slowly.

**Host-originated UI**
- VBA `MsgBox` and `InputBox` have no route to the page on any carrier, the desktop included. Only the CLI installs a handler.
- The COM add-in ribbon buttons are drawn by `apps/dna-calc-desktop/src/ribbon.js`. It attaches to `#dc-workspace`, which only the deleted old page had, so they no longer appear.
- RibbonX tabs from `.xlam` and `.xll` add-ins were drawn only by the old page's add-in panel. Its removal took them off the page. The parser (`calc-host-vba` `RibbonDocument`) remains.

**Other views**
- **Inspector:** usable. The overview counts, errors, atlas and tabs all render.
- **Notebook:** "Draft from workbook structure" produces an empty draft for a sheet that has a formula.
- **Model map:** draws one box per sheet with a formula count and nothing inside.
- **App and Forms maker:** both correctly say "No App is defined yet". "Create App page" is the only way in.

## The views we support

**Built-in views**, in their default order:

| View | What it is for |
|---|---|
| **Classic** | Excel for Windows' window: the same ribbon tabs and groups, Alt key tips, Quick Access Toolbar, Name Box and formula bar, grid, sheet tabs, status bar, right-click menus and dialogs, behaving the same way. |
| **Inspector** | Explains the workbook: precedents, dependents, trace, issues, calculation and the inventory, for the selection or the whole book. |
| **Notebook** | Reads a workbook as an ordered chain of formulas and prose, with Jupyter's keys. |
| **Model map** | Draws the workbook's structure and wires. |
| **App** | Runs the workbook's authored input-and-output page. |
| **Forms maker** | Authors that page. |
| **Formula Explorer** | The level-0 formula workbench, docked or standalone. |

**Custom views.** A Custom view is a front end that someone assembles from our public building blocks; it is a view in its own right, parallel with Classic.
- It is defined by a document (`dna.view/1`), not by code. The document gives the chrome (menus, toolbars, a ribbon or none, panels, status items), the stage (grid, pages, other components), the keymap and the theme.
- Several Custom views can be installed and run side by side in the app. Each has its own name in the view list.
- **Creating one.** "New Custom view" starts from a template:
  - **Retro**, the default starter: Excel's pre-ribbon window, with the menu bar (File, Edit, View, Insert, Format, Tools, Data, Window, Help) and the Standard and Formatting toolbars, over the same commands.
  - **Excel Ribbon**: a copy of Classic's ribbon table, which can then be changed without limit.
  - **Agentic**: what knowledge work in a spreadsheet might look like in 2032.
    - Very few fixed controls.
    - A chat area and a microphone.
    - Suggestions that keep updating as the person works, like a much wider IntelliSense: the next formula, a check, a chart, a fix.
    - It runs on the same contract as everything else:
      - An agent's change is a proposal, shown through the seam's preview.
      - It lands only when the person accepts it, as one step in the one history.
    - It also tests whether the contract serves an agent as well as it serves a person.
  - **Blank**.
- No compatibility claim applies to a Custom view. Its title bar says it is a Custom view.

**Classic allows limited customization.**
- Its content changes only Excel's way: Customize Ribbon, Customize Quick Access Toolbar, `Excel.officeUI`, `.exportedUI` (U2).
- A skin may change only its look.
- Anything beyond that is made by copying Classic into a Custom view from the Excel Ribbon template.

## Arrangements: which views the app presents

An **arrangement** (`dna.arrangement/1`) sits above the views and decides what the app presents. This is a layer Excel does not have. It says:
- which views appear, in what order;
- which view opens first;
- whether the person can switch views and change the arrangement.

**Presets:**
- **Default:** Classic opens first. The other built-in views and any installed Custom views are in the title-bar view menu.
- **Classic only.**
- **Chosen views:** any subset, for example Classic and Inspector, or a single Custom view.
- **App only:** the workbook's App page and nothing else, for model users.

**In the title bar:**
- The view menu shows the current view's name with a drop-down (for example "Classic ▾"). It lists the arrangement's views, then "New Custom view…" and "Arrange views…".
- When the arrangement presents one view, the menu shows no list. "Arrange views…" stays reachable from File > Options unless the arrangement is locked.

**Where an arrangement comes from**, strongest first:
1. **The installation.** A packaged deployment, for example an App-only build of a workbook, may lock its arrangement.
2. **The person's settings.**
3. **The workbook.** A workbook may carry a suggested arrangement, for example "open as App". It is offered under Try-On and never applied unasked. It can never lock the recipient out of their other views.

This replaces SKIN_ARCHITECTURE 7.5's rule that App always shows a return to Classic. App keeps that return unless the installation's arrangement is App only.

## Two directions on one set of building blocks

We want two things that pull against each other.

1. **Excel, exactly.** Classic is Excel's interface, including how Excel lets a user customize it. That gives familiarity. It also gives a yardstick: we can judge compatibility and completeness by putting Classic beside Excel.
2. **Anything at all.** A user or an agent can build a completely different spreadsheet-backed app from our building blocks, without touching the internals.

Classic serves the first and Custom views serve the second. They are built from the same blocks.

**The building blocks.** Every front end, Classic included, is assembled from the same public pieces:
- **The contract (`calc-skin`):** what the workbook can do and tell you.
- **The command table:** every command, as an id with its arguments, label, enabled and checked state, and its Excel `idMso` where Excel has one.
- **The components (`dna-kit`, `dna-grid`, `dna-formula-ui`):** grid, formula field, ribbon, menus, toolbars, status bar items, dialogs, panels, the page renderer.
- **The documents:** `dna.view/1` (a Custom view), `dna.arrangement/1` (what the app presents), `dna.skin/1` (look and keymap) and `dna.page/1` (pages).

**Classic uses no private path.** Anything Classic needs becomes a public block first, and a check enforces it. If Classic can be built from the blocks, so can any Custom view.

**Fixed in every view:**
- **Trust.** Macro and extension trust cards, and permission prompts, keep their fixed look and place.
- **Honest data.** A workbook's own cell formatting shows as authored, and no component may show a value as calculated when it was not.

Everything else that [SKIN_ARCHITECTURE.md](SKIN_ARCHITECTURE.md) closed to skins (the Strip always shown, signal colours, the line styles) stays fixed in Classic. In a Custom view, it is a default of the components.

**Proof (U0):**
- Retro is built as a Custom view from the public blocks alone.
- A fresh agent, given only the written block catalogue, builds a working Custom view.

## The boundary we keep and tighten

The skin boundary is right: views are compiled against `calc-skin`, `dna-skin-runtime` and `dna-kit`, and every host speaks one wire. Four rules make it stronger.

1. **Only the shell and kit draw on the page.**
   - Host-side UI travels as data over `calc-skin` and is drawn by `dna-shell` and `dna-kit`, in the same way on every carrier.
   - This covers VBA prompts (`MsgBox`, `InputBox`, `Application.InputBox`, `GetOpenFilename`, `GetSaveAsFilename`, alerts), UserForms, `Application.StatusBar`, add-in ribbons (RibbonX from workbooks and XLLs, COM `IRibbonExtensibility`), CommandBars additions to context menus, and task panes (Office.js, COM custom task panes).
   - No host injects scripts or DOM into the page. `ribbon.js` goes.
2. **The chrome is data.**
   - The ribbon is Excel's tab, group and control tree, kept as a table in Classic's profile. That table grows out of `excel_key_tips.rs`, so key tips and buttons come from one source.
   - Context menus, the Quick Access Toolbar and `Alt+Q` search name command ids from the one command table.
   - A view adds contextual tabs through the `View` trait, which replaces the flat `deck_buttons` list.
   - In Classic, a skin changes only how the ribbon looks. Changes to what is on it are Excel customizations in Excel's format (U2). A skin that travels in a workbook offers its changes under Try-On rather than applying them unasked. Key tips follow the customized ribbon as Excel's do, and an uncustomized ribbon keeps Excel's exact layout and key tips.
   - A Custom view composes its own chrome from the same blocks (see "The views we support").
   - An Excel control we do not have yet is shown disabled and says so, and its key tip gives the honest notice it already gives.
3. **One page on every carrier.**
   - A difference between desktop, browser and serve is a capability in the summary, such as how a file is saved or whether native add-ins exist. The UI reads the capability.
   - No carrier has a UI of its own, and none lacks a route the others have.
4. **The mechanical checks follow the rules.**
   - `architecture.json` already keeps views off hosts and engines. Add two checks:
     - Views may not depend on `dna-shell`.
     - The desktop app may serve only the bridge script into the page.
   - A third check keeps Classic on public blocks: `dna-view-classic` uses only items exported in the block catalogue.

## Milestones

Each milestone is done when its exit test passes on the desktop installer and in the browser.

### U0: The contract and the blocks are complete and stable
Everything else builds on this, so it runs first, alongside U1.
- **Contract gaps** (`calc-skin`, served by `calc-skin-host`):
  - **Host-originated surfaces** as typed requests with answers: VBA prompts and file dialogs, UserForms, `Application.StatusBar`, add-in ribbons and menus, task panes. U3 draws them; the contract part lands here.
  - **Command state** for chrome: checked and current value for the selection (Bold on, font name, number format, alignment), next to `enabled`. Today `CommandSpec` has only `enabled`.
  - **The full sheet and workbook vocabulary:** insert, delete, move or copy, hide and unhide, tab colour, protect, group sheets.
  - **One route in:**
    - Remove `SkinIntent` from `calc-host` (dc-jq042). Its hold, dc-k4jeh, closed on 2026-12-01. It still has callers in the desktop app, serve and the CLI.
    - Finish HOST_LAYERS 8.2, so the page, VBA and COM share one selection and one active cell.
- **Stable:**
  - The contract carries a version in its hello.
  - Changes within a major version only add.
  - A reference is generated from the crate.
- **Proven on every carrier:** one contract conformance suite runs against the browser worker, the desktop, serve and in-process.
- **View plumbing:**
  - The view registry takes views defined by documents as well as compiled ones. One compiled Custom view mounts any `dna.view/1` document, and several can be installed and run at once.
  - Arrangements (`dna.arrangement/1`) come from the installation, the person's settings and the workbook, in that order of strength, and they cover all four presets.
  - The title bar has the view menu ("Classic ▾") with "New Custom view…" and "Arrange views…". It replaces today's row of view buttons.
  - "New Custom view" offers the Retro, Excel Ribbon, Agentic and Blank templates.
- **A catalogue of blocks:**
  - The command table exported as data (id, arguments, label, state, `idMso`).
  - The component catalogue, menus and toolbars included.
  - JSON Schemas for `dna.view/1`, `dna.arrangement/1`, `dna.skin/1` and `dna.page/1`.
  - Written so an agent can compose a Custom view from the catalogue alone.
- **Working version: Retro.**
  - Retro is the first Custom view, built from public blocks only: the pre-ribbon menu bar, the Standard and Formatting toolbars, the formula bar, the grid, sheet tabs and the status bar, over the same commands.
  - Menu items Excel had that we lack are shown disabled and say so.
- **Exit:**
  - The conformance suite passes on all four carriers.
  - Retro runs as a Custom view, alongside a second Custom view made from the Excel Ribbon template.
  - Each arrangement preset works: Default, Classic only, chosen views, one Custom view only, App only.
  - An agent given only the catalogue builds a working Custom view.
  - The Classic-uses-public-blocks check passes.

### U1: Classic editing and the grid work like Excel
- **Typing**
  - The in-cell editor puts the text at the caret.
  - No key is lost or misrouted at any typing speed.
  - IME and inserted text start an entry in Ready mode.
- **Modes:** Enter, Edit and Point follow Excel, including F2 cycling and the arrows in each mode (dc-kiafv).
- **Grid**
  - The grid scrolls through the whole sheet with the wheel, the scroll bars and the keyboard. It draws only what is visible, but nothing stops at a drawn block's edge.
  - Resize targets and live preview match Excel (dc-necv1).
- **Sheets:** + button, and the full tab menu: Insert, Delete, Rename, Move or Copy, Tab Color, Hide, Unhide, Select All Sheets (dc-e0v7r).
- **Status bar:** mode, Sum, Average and Count of the selection, the view buttons and the zoom slider.
- **Exit:** the owner's 2026-12-20 list passes, and a smoke case types a formula sheet at 30 keys a second with nothing lost.

### U2: Excel's ribbon and File backstage
- **Ribbon:** File, Home, Insert, Page Layout, Formulas, Data, Review, View and Developer, with Excel's groups and controls from the one table. Commands we have are live; the others are disabled and say so (dc-xsjc1).
- **Excel's names and customization format:**
  - Every tab, group and control in the table carries Excel's own `idMso`: `TabHome`, `GroupClipboard`, `Bold`, and so on. Microsoft publishes the full list as the Office control identifier tables.
  - With one set of names, three things resolve against the same table: add-in RibbonX (`idMso`, `insertBeforeMso`, `insertAfterMso`, `startFromScratch`), Excel's user customizations, and our skins.
  - We read and write Excel's own customization format:
    - the live per-user file `%LOCALAPPDATA%\Microsoft\Office\Excel.officeUI`;
    - the `.exportedUI` file from Excel's Options > Customize Ribbon > Import/Export.
  - Both files are `customUI` XML in the `http://schemas.microsoft.com/office/2009/07/customui` namespace. Tabs and groups are addressed by `idQ="mso:…"`, and the Quick Access Toolbar sits in `<mso:qat>`. For example, this PC's file hides the Draw tab with `<mso:tab idQ="mso:TabDrawInk" visible="false"/>`.
  - On Windows, DNA Calc applies the user's existing Excel customizations at start. A user can import and export `.exportedUI` files on every platform.
  - Customize Ribbon and Customize Quick Access Toolbar are Excel's own dialogs, writing the same format.
- **File backstage:** New, Open, Save, Save As, Print, Close. It replaces the raw file input.
- **Quick Access Toolbar:** Save, Undo, Redo. `Alt+1…9` work.
- **Look:** a DNA tab holds the views, Inspector panels and Explore formula. Strand tokens style the chrome at Excel's density, light and dark.
- **Exit:**
  - A screenshot of Classic beside Excel at the same window size shows the same tabs and groups.
  - Every live button runs its command in a smoke case.
  - An `.exportedUI` exported from Excel, with a hidden tab, a custom group of built-in commands and a QAT change, imports and shows the same. Exporting it back gives a file Excel imports.

### U3: Host UI through the contract
- **The contract:** `calc-skin` gains the host-originated surfaces of rule 1, as typed requests with answers. The shell draws them, and one implementation serves every carrier.
- **VBA:** `MsgBox`, `InputBox`, `Application.InputBox` and the file dialogs work in a running and a debugged macro on desktop, in the browser and on serve. UserForms show through the same route.
- **Add-ins:**
  - Their RibbonX tabs appear in the ribbon and their callbacks run.
  - COM add-in buttons appear in the ribbon, and `ribbon.js` is deleted.
  - CommandBars additions appear in the context menus.
- **Status and panes:** `Application.StatusBar` shows in the status bar. Office.js and COM task panes open in the shell's panel slot.
- **Exit:**
  - An `.xlam` with customUI shows its tab and runs its callback.
  - A macro's `MsgBox` and `InputBox` take answers on desktop and in the browser.
  - A COM add-in's button appears and runs.

### U4: Every other view does its job
Each view gets one task that a user can do from a sample workbook, written as a smoke case:
- **Inspector:** select a cell and read its precedents, dependents and trace. `Ctrl+[` and `Ctrl+]` follow Excel.
- **Notebook:** "Draft from workbook structure" and "Start with selected cells" give the sheet's formula chain. Edit a cell and run it.
- **Model map:** a small model shows named inputs, formulas and wires. Clicking a box selects it in Classic.
- **App and Forms maker:** pick inputs and outputs from the candidate rail, create the page and run it.
- **Formula Explorer:** "Explore formula" on a cell opens it with the cell's inputs, and "Apply to cell" writes back.

**Exit:** the five smoke cases pass.

## Order

- U0 and U1 come first and run together: U0 because everything builds on the contract, U1 because daily editing is broken.
- U2 builds its ribbon on U0's command table and command state.
- U3 draws the surfaces U0 adds to the contract. Its prompts (`MsgBox`, `InputBox`) can follow as soon as their contract part lands.
- U4 runs alongside U2 and U3, one view at a time.

The beads sit under epic dc-1vsn6.
