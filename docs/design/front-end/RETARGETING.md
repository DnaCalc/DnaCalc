# Changing the screen technology: where the boundaries are

Design rule, 23 December 2026, from the owner's direction the same day. The embedded browser on Windows and Leptos in the page are today's choices, not limits. A faster native Windows interface may come as an experiment, and other platforms may change later. Either should be a clear rewrite of drawing code, easy to get working right.

## The rule

**Two boundaries carry a change of screen technology. Keep them clean, and add no third layer for it.** We expect to rewrite drawing code. We do not write a general toolkit interface, or a second implementation nobody uses, to avoid that rewrite.

| | `calc-skin`, with `dna-skin-runtime` | CalcForms |
|---|---|---|
| **Covers** | What a window shows of the workbook and what a person can do to it | What a form or dialog is: its controls and how they behave |
| **Holds** | Commands and their conditions, edits, queries, watches, selection, undo, keymap, input modes, entry in progress | Controls, layout, focus, tab order, events, text editing, the look |
| **Takes in** | `KeyInput`, commands, typed edits | Mouse, key, character and clipboard input, in points |
| **Gives out** | Typed answers, frames, command state | The Scene (a list of shapes and text), focus, and each control's role, name and value |
| **Asks its host for** | A carrier to the workbook | Text measuring, clipboard, timers, and later cells for `RowSource` and `ControlSource` |
| **Never knows** | Pixels, elements, fonts, controls | Workbooks, commands, the browser, the window system |

They meet in the code for one dialog or panel. It reads and commits through `calc-skin`, and states its fields as data. Neither library calls the other.

The worksheet grid is outside CalcForms. It gets its cells and geometry through `calc-skin` and has its own drawing code for each platform.

`crates/calc-grid-draw` is the first part of that. It makes one printed page into a *drawing list*: plain data that says where every line, fill and character goes. Two separate functions paint it, one as a picture and one as a PDF, and `dnacalc print` uses them. A new platform writes one more function over the same list. The print preview still draws through `dna-grid`.

The grid on the screen has two layers (`dna-grid`, `painted.rs`). The table answers the pointer, the keyboard and screen readers. Over it stands a picture of the cells, painted with WebGL2:

- `painted/cells.rs` turns rows into a drawing list in whole screen pixels, with Excel's measures. It knows nothing of a browser.
- `painted/webgl.rs` paints the list, and `painted/characters.rs` gets the characters from the host as plain data (`crates/calc-glyphs`). Windows draws them itself (`calc-platform-desktop`, `characters.rs`), so the text has Excel's pixels. Elsewhere our own rasteriser draws them from the system's fonts.
- A cell that the painter does not draw yet, such as turned text, stays a gap in the picture, and the table shows through. Without a graphics chip the table shows everything. In a page whose host gives no characters, the browser draws them.
- Both layers take every place from the sheet's row heights and column widths (`places.rs`). Nothing measures the page, so a cell's content can't move a row.
- `dnacalcGrid.report()` in the page tells a test where everything was drawn.

A native window would keep `cells.rs` and `calc-glyphs` and replace the other two.

## In practice

1. **Rules live outside drawing code.** A decision that a second screen technology would also need, such as what a key does or which field is grey, goes in a file with no `leptos` or `web-sys`. `apps/dna-kit/src/dialog/model.rs` is the pattern: `frame.rs` beside it only draws.
2. **Drawing code may use its platform fully.** It need not be portable or share an interface with another platform's. Keep it in its own files, so it is plain what a rewrite replaces.
3. **Platform services stay in the drawing code**: input methods, screen readers, clipboard formats, scaling and scrolling.
4. **Tests of behaviour do not need a page.** They run on the model or `dna_skin_runtime`. Page tests check drawing, input and timing.
5. **No early abstraction.** Move a rule out of drawing code when that code is changed or a second user exists, not in a sweep beforehand.

[SKIN_ARCHITECTURE](SKIN_ARCHITECTURE.md), section 3, forbids `leptos` and `web-sys` in `dna-skin-runtime`, and it uses neither today. The architecture check does not test for them yet. `dna-kit`, `dna-shell` and `dna-grid` mix rules and drawing.

## What a native Windows interface would reuse

- **Reused as it is:** `calc-skin`, `dna-skin-runtime`, the dialog descriptions, view and page files, and the host. The connection can be a direct call in one process.
- **Reused from CalcForms:** the controls, and its Windows drawing code (`calcforms-pal-win`) as a start.
- **Rewritten:** the drawing in `dna-kit`, `dna-shell` and `dna-formula-ui`, and the grid's drawing.
- **New:** a link to Windows' screen reader interface and input methods.
- **The JIT becomes available** to DNA Calc's own CalcForms windows, because it cannot run inside a browser page but can run in a Windows process.

This does not reopen ruling D7 (Leptos in WebView2 is the baseline). It says how to keep the choice open.

## DNA Calc's own windows on CalcForms

Since 24 December 2026 the dialogs of `dna-kit` are CalcForms forms, on the owner's direction of the evening before. `apps/dna-forms` is the whole seam:

- **In:** a `Form`, plain data that says what the form shows now: each control's kind, place in points, caption, value, rows, and whether it is usable and shown.
- **Out:** `Event`s, what the person did. The owner answers with the next `Form`. There are no other calls, except to move the focus.
- `runtime.rs` holds the one compiled CalcForms library of the page and finds the differences between two `Form`s. It knows no page. `view.rs`, with `web/own-forms.js` in `dna-calc-preview`, is the page's part: a canvas, the unseen elements for screen readers and tests, and the keys. A native window would replace those two.
- The rules of a dialog stay in `dialog/model.rs`, its layout in `dialog/layout.rs`.
- What a dialog shows beside its fields, such as Sort's levels, the Name Manager's list or the sample in Format Cells, is a `Kind::Own` of its spec: a function that gives a `Piece` (`dialog/piece.rs`), which is controls at their places in points. The layout keeps room for it, and it hears the events of its own controls. No page elements stand in a form.

### The ribbon

A ribbon tab is one form. `ribbon_form/layout.rs` in `dna-kit` places its groups and buttons and decides what a narrow or low window folds; it knows no page. `ribbon_form.rs` makes the `Form` from that and from the state of the commands. A press goes back to `command_bar.rs`, whose menus open under the button's place in the form.

Two settings of `FormView` serve such a form. With `quiet` a click on a button leaves the focus where it was, on the sheet. With `keep` a form that comes and goes keeps its controls, so that a tab seen before returns at once.

### Menus

An open menu of rows is a form of its own (`menu_form.rs` in `dna-kit`, with CalcForms' `MenuList`). The owner keeps which menus are open and where the keys are. The keys go to the unseen element of a row, and the menu marks the row that has them. The pointer's part comes back as events: a row was chosen, a row wants its submenu, the submenu was left. The bars, the cell menu, the menus of the sheet tabs, of objects, of the status bar and of filter arrows use it. A menu that the mouse opened leaves the keys where they were; the first Up or Down brings them into it.

In a narrow window a toolbar's More menu takes in boxes to type in, such as Font and Zoom. Each has a line of its own between the rows, and the same rules as in the ribbon (`Boxes` in `ribbon_form.rs`).

A menu that offers colors, lines, shapes or styles has a gallery between its rows (`Kind::Gallery`, CalcForms' `Gallery`). `samples.rs` in `dna-kit` makes each picture as an SVG file. The arrow keys go to the nearest picture in their direction.

The list of values of a filter arrow is a second form below the entries (`filter_list.rs` in `dna-grid`). Its rows are a `Kind::Tree`, of which only those near the view have page elements, because a filter can have 10,000 values. The arrow keys go from one form to the other.

### Toolbars

The Quick Access Toolbar and the toolbars of views are forms of the ribbon's buttons (`toolbar` in `ribbon_form.rs`). `command_bar.rs` decides from their widths what goes under More. A form takes its colors from the CSS tokens of its place in the page, so a toolbar on the title bar has that bar's colors. Two forms on one page can have different ones: each `Board` of `runtime.rs` keeps its own.

### Sheet tabs and status bar

The tabs are one control of a form (`sheet_tabs.rs` in `dna-shell`, `Kind::SheetTabs`, CalcForms' `SheetTabs`). It draws them, scrolls them and shows where a dragged one goes. A click, a double click and the menu are the owner's, which listens to the page elements of the tabs, so that Ctrl and Shift, a formula that is being typed and the keyboard work as before.

Each item of the status bar gives its texts, buttons or slider as data (`strip.rs`, `status_bar.rs`), and `strip_form.rs` places them: from the left, and from the figures on at the right end. A text that finds no room is cut off, and its tip has all of it.

### The File page

Two forms side by side (`file_page.rs` in `dna-shell`): what can be done with the file, and what is known of it or the options. The keys go through the buttons of both.

### The print preview

Its controls are one form beside the pages (`printing/controls.rs` in `dna-grid`). What a person entered stays with the preview until the worksheet has it. After a change the last pages stay on the screen, and the controls wait, until the new pages are there. The pages themselves are still page elements.

### Manage views

One form in the panel at the side (`arranging.rs` in `dna-shell`). It shows the draft and keeps only what the draft doesn't have yet: a name until the keys leave its field, and a clicked box for one frame, since the draft may refuse it. A file comes in through the page's own file button, which is hidden.

### Side panels

A panel is a form as wide as its place in the dock (`pane_form.rs` in `dna-kit`). Its owner gives a function that places the controls in the room there is, and it runs again when the size changes. One that needs more height scrolls. `FormView` has `beside` for it: the form opens without the focus and gives it up when the focus goes elsewhere. Navigation and the PivotTable Fields use a list whose rows open and close (`Kind::Tree`, CalcForms' `TreeList`). What can be dragged says so with a mark on its page element, and so does each place that takes it, so a drag needs nothing from the form.

All forms share one drawing surface, and a form that has not changed does not draw again. So a form that wants its drawing compares the number of its own last one with the surface's, and draws in full when another form drew since.

### What still draws with page elements

The Studio, which writes views and skins as text.

The formula bar and the Name Box stay the page's own text fields for now. A CalcForms field gets its keys through an unseen page field, and typing a formula, with input methods and dictation, is where a detour costs most and gains least.

The table under the painted grid goes when the painter's own layer answers the pointer, the keyboard, the cell editor and screen readers. The Notebook, Model map, Inspector and App views keep their page elements until one of them needs a second platform.
