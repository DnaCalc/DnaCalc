# DNA Calc UI plan (2026-12-21)

This plan covers the page that every view shares, for desktop (WebView2), the browser and `dnacalc serve`. The detailed contract stays in [SKIN_ARCHITECTURE.md](SKIN_ARCHITECTURE.md). This plan says what to build next and in what order.

## What each view is for

- **Classic** is Excel for Windows' window. A user who knows Excel finds the same ribbon tabs and groups, Alt key tips, Quick Access Toolbar, Name Box and formula bar, grid, sheet tabs, status bar, right-click menus and dialogs, and they behave the same way. DNA Calc's own additions (view switcher, Inspector panels, Explore formula) sit beside Excel's chrome, on a DNA tab and in the title bar. They never replace an Excel control.
- **Inspector** explains the workbook: precedents, dependents, trace, issues, calculation and the inventory, for the selection or the whole book.
- **Notebook** reads a workbook as an ordered chain of formulas and prose, with Jupyter's keys.
- **Model map** draws the workbook's structure and wires.
- **App** runs the workbook's authored input-and-output page. **Forms maker** authors that page.
- **Formula Explorer** is the level-0 formula workbench, docked or standalone.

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
   - A skin changes how the ribbon looks: colours, density, a compact one-row form.
   - Changes to what is on the ribbon (hiding, adding, moving or renaming tabs, groups and commands) are always made as Excel customizations, in Excel's format (U2). A user makes them in Customize Ribbon. A skin that wants them carries them in that same format, and a skin that travels in a workbook offers them under Try-On rather than applying them unasked.
   - Key tips follow the customized ribbon as Excel's do. An uncustomized ribbon keeps Excel's exact layout and key tips.
   - An Excel control we do not have yet is shown disabled and says so, and its key tip gives the honest notice it already gives.
3. **One page on every carrier.**
   - A difference between desktop, browser and serve is a capability in the summary, such as how a file is saved or whether native add-ins exist. The UI reads the capability.
   - No carrier has a UI of its own, and none lacks a route the others have.
4. **The mechanical checks follow the rules.**
   - `architecture.json` already keeps views off hosts and engines. Add two checks:
     - Views may not depend on `dna-shell`.
     - The desktop app may serve only the bridge script into the page.

## Milestones

Each milestone is done when its exit test passes on the desktop installer and in the browser.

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

- U1 comes first, because daily editing is broken.
- U2 and U3 follow. They share the ribbon table, so U2's table lands before U3 adds add-in tabs to it. The U3 prompts (`MsgBox`, `InputBox`) do not depend on the ribbon and start alongside U1.
- U4 runs alongside U2 and U3, one view at a time.

The beads sit under epic dc-1vsn6.
