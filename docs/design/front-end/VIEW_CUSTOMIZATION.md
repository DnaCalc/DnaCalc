# One way to change every view

Design, 23 December 2026, from the owner's question the same day: two levels of customization (own views
edited freely, shipped views changed through a skin), or one simple way for everything with "revert to factory
settings"? This note takes the second and says what it costs. Status: proposed; the data rules in section 6
are built (`apps/dna-skin-runtime/src/factory.rs`), nothing is drawn yet.

## 1. What a person sees

- **One list of views.** Classic, Retro, Agentic, Notebook, Inspector, Model map and App come with DNA Calc. A
  person's own views stand in the same list. The only difference is where a view came from.
- **One "Customize" for every view**, whichever view it is. It asks one thing first: change this view
  itself, or make a new named view that starts as this one. There is no second mechanism for the shipped ones.
  (Govert, 24 Dec 2026. In the menu since that day as "Customize <name>" with the two ways under it; for the
  views that have no document yet, both are shown as not built.)
- **A shipped view that was changed says so** ("Grid · changed") and has **Undo customization** (Govert's
  name for it, 24 Dec 2026; "Revert to factory settings" before). The version that came with DNA Calc is
  always underneath; undoing drops the person's version and nothing else.
- **Names on trial since 24 Dec 2026**: Classic is shown as "Grid" and Retro as "Grid - Retro", directly after
  it. The ids stay `classic` and `custom.retro`. The names are in one place, `shown_name` in dna-kit's
  session, which every screen that names a view reads.
- **Retro comes with DNA Calc since 24 Dec 2026.** A window whose installation states nothing of its own takes
  `workspace::product()`, which brings the Retro document as a view of the installation. It cannot be changed
  in place yet, only copied ("Make a new view that starts as Grid - Retro"). An own view a person made
  earlier under the id `custom.retro` is not offered while the shipped one has that id; the window says so.
  This is a first step and not the factory layer of section 3: that replaces it.
- **Not decided**: whether each App is a view, and whether Forms maker is a view or a tool. The menu keeps
  both easy to move.
- **Duplicate** makes a view of one's own from any view. Only own views can be deleted. A shipped view can be
  left out of the window (Arrange views does that today) but not deleted.
- **Reset all views that came with DNA Calc** is one action. It is drawn by the window's frame, not by a
  view, so a broken view cannot hide it. Own views are not touched by it.
- **A new DNA Calc with a new Classic**: a person who changed Classic keeps their Classic and is told once
  that a new one came. They can take the new one (their version is kept as an own view, "Classic (mine)") or
  stay. Nothing is merged by guessing.

"New view" becomes: duplicate any view, or start blank. The starters (Retro, Excel Ribbon, Agentic, Blank)
stop being a separate idea: Retro and Agentic are shipped views, Excel Ribbon is a duplicate of Classic.

## 2. What the code has today

| | Own view | Shipped view |
|---|---|---|
| Described by | a `dna.view/1` document: work area, menus, toolbars, ribbon, panels, pages, keys, look, command sequences | Rust: Classic is a `Composition` (three stage blocks, a ribbon flag, a panel); Notebook, Inspector, Model map and App are code that draws its own work area |
| Changed by | editing the document | a skin, and Classic takes only its look: keys, commands, panels and pages are left out (`commands::takes_skin`, `skin::left_out`) |
| The Excel ribbon | a copy in the document (`RibbonProfile::snapshot`) | the profile, plus the person's layer in their settings (`Workspace.ribbon`) |
| Kept in | `Workspace.views` | the build |
| Put back by | deleting it | nothing: there is no "as it came" for a skin applied to Classic except removing the skin |

So there are already three ways to change what a view shows (a document, a skin, the ribbon layer), and the
shipped views accept the least. That is the two-level design by accident.

## 3. What it takes

1. **Every shipped view is a `dna.view/1` document that ships as data**, as Retro and Agentic already do.
   Classic's document is today's Excel Ribbon starter plus its panel and key tips: the grid as work area, the
   Excel ribbon, name box and formula bar, sheet tabs, Excel's status strip.
2. **Each shipped view's work area is a public block.** `grid` is one. Notebook, Inspector, Model map and App
   each need theirs published (`notebook`, `inspector`, `model-map`, `app`), with the commands they bring. Their
   documents are then small: the work area and a toolbar. This is the real work, and it is the same work the
   move to the new interface does anyway, because a block is what gets a new drawing.
3. **A document may carry a shipped view's ID.** Today a document's ID must begin `custom.`. A person's
   changed Classic is a document with the ID `classic`, kept beside the revision of the factory document it
   was made from.
4. **A skin becomes a set of changes applied to a view**, any view. Applying one edits that view's document
   (look, keys, panels, commands), and Revert undoes it. `takes_skin`, `left_out` and "a skin becomes a
   Custom view" go. A skin's look can still be applied to all views at once.
5. **The ribbon layer folds into Classic's changed document.** A person's ribbon changes are changes to
   Classic. Their saved layer is applied once to the factory Classic to make their changed Classic. Reading
   an Excel settings file (U2.06) gives a changed Classic in the same way.
6. **The window checks a changed view when it starts.** If it no longer passes (a block or command it names
   is gone), the window opens the factory version for this session, says so, and offers Revert. The person's
   version is not thrown away by the window.

## 4. What stays fixed

- **A shipped view's ID and that it exists.** Commands, links and macros name `classic`.
- **What a block does inside.** Editing a cell, selection, scrolling, the Notebook's cells, the map's
  drawing. A document places a block and sets its published properties; it does not reach into it.
- **What a command does, and when it is allowed.** A view chooses where a command is shown and which key
  runs it, never what it does or whether a read-only workbook refuses it.
- **The Safety keys** (`Keymap::SAFETY_KEYS`) and the frame's own controls: the view list, Reset all, and the
  way back to a working view.
- **Approvals.** Macro and file questions are the host's and are not part of any view.
- **The factory Classic is the Excel reference.** Comparisons with Excel and the browser suite run on factory
  documents, whatever the person on that machine changed.

The Quick Access Toolbar stays the person's own across views, as in Excel, and has its own reset.

## 5. Who may change what

An organization's deployment can already say that people do not configure views (`configure: false` in an
arrangement). That rule covers editing shipped views too: no Edit, no Revert needed. A deployment's bundled
views are shipped views for this purpose, with the deployment's document as their factory version.

## 6. The data rules (built)

In the person's settings (`dna.workspace/1`), beside `views` (their own):

```json
"changed": [ { "based_on": "<revision of the factory document>", "view": { "schema": "dna.view/1", "id": "classic", ... } } ]
```

`factory.rs` holds the rules, with no drawing code:

- `Factory`: the shipped documents, each with a revision (a hash of its text).
- `status(id)`: as it came, changed, changed and a new version came, own, or unknown.
- `shown(id)`: the document the window runs, and whether it is the person's.
- `change(view)`: keeps a changed shipped view (refused if it equals the factory one: that is a revert).
- `revert(id)`, `reset_all()`: drop one or all changed shipped views; own views stay.
- `duplicate(id, new_id, name)`: an own view from any view.
- `take_new(id, keep_as)`: the factory version again, the person's kept as an own view.
- `fall_back(id)`: for this session the factory version is shown; the changed one stays stored.

Settings written before this have no `changed` and read as "everything as it came".

## 7. Order of work

1. The data rules and their tests (done with this note).
2. With the new interface: publish each shipped view's work area as a block and write its factory document.
   Classic first, since its blocks are public already.
3. The list, Edit, Revert, Duplicate and Reset all in the new interface's menu. The frame draws Reset all.
4. Fold the ribbon layer and skins into changed documents, with the one-time conversion of saved settings.
5. Remove `Composition`, `takes_skin`, `left_out` and the starters once nothing uses them.

## 8. Not decided

- Whether the Quick Access Toolbar should instead belong to a view. This note keeps it the person's.
- Whether "Take the new version" should try to carry the person's ribbon changes over. `ribbon::renewal`
  can do that for a ribbon today; for menus and toolbars nothing can yet. This note carries nothing over.
- Whether a workbook's suggested views may suggest a changed shipped view. This note says no: a workbook
  brings own views only.
