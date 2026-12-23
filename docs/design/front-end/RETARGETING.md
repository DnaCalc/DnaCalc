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
