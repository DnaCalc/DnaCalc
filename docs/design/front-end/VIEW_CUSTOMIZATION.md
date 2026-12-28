# One way to change every view

Design, 23 December 2026, from the owner's question the same day: two levels of customization (own views
edited freely, shipped views changed through a skin), or one simple way for everything with "revert to factory
settings"? This note takes the second and says what it costs. Status: proposed; the data rules in section 6
are built (`apps/dna-skin-runtime/src/factory.rs`), nothing is drawn yet.

## The test: View, App, Panel

> **Does it make sense with any workbook you open? If yes, it is a view. If it only means something with this
> workbook, it is part of the workbook.**

(Govert, 24 December 2026, from the thread on the story of flexible views. These three words are the terms:
use exactly them in the product and in the notes.)

- A **View** is a way to see and work on any workbook: Grid, Grid - Retro, Notebook, Model map, a person's
  own. Views come with DNA Calc or are the person's, and are what this note is about.
- An **App** belongs to its workbook, as a sheet does. It is listed by its own name under "Apps in this
  workbook", travels in the file, and is edited in the App builder, which is where "New App…" leads. The App
  builder is not a view in the list.
- A **Panel** stands beside whatever view is shown and is about what is selected there: Explore formula, the
  Inspector panel. Whether Inspector is a Panel only is not decided (24 Dec).

What a view or an App shows is backed by cells, by defined names, or by both. A block must be able to bind
to a name that has no cell behind it. The contract cannot yet give such a name's value; see section 9.

> **A view is never connected to a database itself. Data from a database reaches a view only through the
> calculation engine, by functions or similar.**

(Govert, 24 December 2026: "Careful - a view must not be hooked up to a database, only through the calc engine
using functions or similar.") The same holds for an App and a Panel, and for every other source of data: the
contract gives a page the workbook and nothing else. SQLite, CalcDb and add-ins widen what the engine can
calculate, and so what a view can show, without the view knowing where a value came from.

In the menu since 24 Dec: App and App builder (the Forms maker) stand under "Apps in this workbook", after the
views. A workbook holds one App today, so there is no list by name and no "New App…" yet.

## 1. What a person sees

- **One list of views.** Grid (Classic), Grid - Retro, Agentic, Notebook, Inspector and Model map come with DNA
  Calc. A
  person's own views stand in the same list. The only difference is where a view came from.
- **One "Customize" for every view**, whichever view it is. It asks one thing first: change this view
  itself, or make a new named view that starts as this one. There is no second mechanism for the shipped ones.
  (Govert, 24 Dec 2026. In the menu since that day as "Customize <name>" with the two ways under it; for the
  views that have no document yet, both are shown as not built. Grid - Retro is changed in place: the
  person's version is kept in `changed` of their settings, beside the one that came.)
- **A shipped view that was changed says so** ("Grid · changed") and has **Undo customization** (Govert's
  name for it, 24 Dec 2026; "Revert to factory settings" before). The version that came with DNA Calc is
  always underneath; undoing drops the person's version and nothing else.
- **The Grid is one view with two looks (Govert, 28 Dec 2026).** The list of views has "Grid" once. While the Grid
  has the input, the switch "Menus and toolbars instead of the ribbon" stands under the views. Underneath they
  stay two documents. `menus` in the person's settings remembers the look; the window opens on it where its
  arrangement opens on either. Manage views has one line for both, unless an arrangement has only one of them.
  The rules are in `workspace.rs` and `arrange/grid.rs`.
- **Names on trial since 24 Dec 2026**: Classic is shown as "Grid". Where the two looks have to be told apart, as
  in Customize, Retro is "Grid with menus". The ids stay `classic` and `custom.retro`. The names are in one place, `shown_name` in dna-kit's
  session, which every screen that names a view reads.
- **Retro comes with DNA Calc since 24 Dec 2026.** A window whose installation states nothing of its own takes
  `workspace::product()`, which brings the Retro document as a view of the installation. It can be changed in place or copied; Manage views marks a changed one "customized" and has Undo
  customization for it and Undo all customization. An own view a person made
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

Where this stands on 24 December 2026:

- Retro ships as a document and is changed in place (`Workspace.changed`, `workspace::keep_view`).
- The Model map is the first view of DNA Calc's own code done this way. Its work area is the block
  `model-map`, with its commands, Escape, selection, reveal and what it shows of a large workbook registered
  for the block (`Registry::block_commands`, `block_cancel`, `block_locate`, `block_reveal`, `block_fit`). The
  view itself is a `Composition` of that block and five tools.
- A composition gives its document as it came (`Composition::document`): the work area and its tools as one
  toolbar. The window holds these in `Deployment.built_in`, which no file states. It runs the code's view
  until the person changes it; then their document stands in its place, under the same ID and in the same
  place in the list, and Undo customization brings the code's back. Customize in the view menu offers both
  ways for such a view.
- A workbook's suggestion and a view file in Manage views cannot replace one of DNA Calc's own views: a file
  with a bare built-in ID is refused there, and a copy gets an ID that starts with `custom.`.
- The Notebook is done the same way: block `notebook` and six tools. Its keys were tied to the view's ID and
  now go with the block (`Session::enable_notebook_keys(block)`), so the person's version and a copy under
  another name take keys as the Notebook does. A document knows one key profile, so the Notebook's document
  names the Excel profile, and only the code's view names `jupyter` (`view::COMMAND_PROFILE`). A second
  Notebook block in one window would share the one chain: the block is one per document, and the state is
  the window's.
- Inspector is a panel only (the coordinator's choice on 24 December; Govert has not answered the question).
  `Arrangement::PANEL_ONLY` names it: the Default arrangement leaves it out of the views, Manage views does
  not offer it, and its panel is a tool of the window, listed under Panels next to Explore formula and opened
  by Alt+Shift+2. The panel draws the same five tabs and tools as the view did. To turn back, take the name
  out of `PANEL_ONLY`: the view is still installed, and an arrangement that names `inspector` gets it today.
- Not done: Inspector as a document (it is no view by default, so nothing is planned), Classic (its ribbon is changed in
  Customize Ribbon; point 5 of section 3), skins (point 4), and removing `Composition` (it is now the way a
  built-in view says what it is, so step 5 below needs another look).

## 8. Not decided

- Whether the Quick Access Toolbar should instead belong to a view. This note keeps it the person's.
- Whether "Take the new version" should try to carry the person's ribbon changes over. `ribbon::renewal`
  can do that for a ribbon today; for menus and toolbars nothing can yet. This note carries nothing over.
- Whether a workbook's suggested views may suggest a changed shipped view. This note says no: a workbook
  brings own views only.

## 9. Views and Apps over defined names

Govert, 24 December 2026: "We definitely should think of our views as being flexible about the backing being
cell/grid based vs defined names based (or a mixture)."

What the contract had before this work (read on 24 Dec; the thread on the story of flexible views tried the engine):

- The engine calculates a name that has no cell behind it, also when names use each other, and a cell that
  reads it spills. It refuses an array name inside a function that takes one value (dc-b1l).
- A page can define a name (`NameChange::Define`) and read its text (`DefinedNameFacts`: definition,
  parameters, and `source` only for a direct range or a spill).
- A page cannot read the value of a name that has no cell. `Structure.ports` lists only names that lead to
  cells. So a bound block has nothing to show for such a name.

Built on 24 Dec 2026 (contract 1.65):

- `WorkbookQuery::NameValue { scope, name, at }`, typed `query::NameValue`, answers `DefinedNameValue`: rows,
  columns, the values by rows as a cell the name spills into would hold them (at most 4096, whole rows, with
  `complete`), and `source` when the name stands for cells. The answer has the workbook's stamp and a watch on
  it is answered again after an edit or a calculation. A name that is a function is refused. `at` is the cell
  the name is read from, for names with relative references.
- `Structure.values` (with `value_count`) lists the visible names that calculate a value and stand for no
  cell, without value or size, so the Model map and the App builder can offer them. `NamedPort.spill` marks a
  name that stands for a spill.
- Contract 1.66: a bound slot of a page may be a defined name that stands for no cell. An anchor on a name
  already existed (`PresentationChange::Bind` with `SourceRef::Name`). Now a value binding answers
  `BindingValue::Name` with what the name calculates to, `BoundInput` gives the constant a name is defined as
  and says it is writable, and `EnterBound` writes the entry back as the name's definition. What reads as a
  plain number, TRUE or FALSE is that; anything else is the text; a formula typed into an input is refused. A
  name defined by a formula is shown and never written. A name for one cell is that cell, for reading and
  writing. The change needs the current revision, like every change to a name.
- The page draws it (dna-kit page.rs `named_scalar`, editor.rs `mount_name`): one value as text, an array as
  a small table, an input as a text field. Drawn values have no number format: see point 1 below.
- One change can set up several names and the formulas that read them, in any order (dc-62ywo).

Still proposed, not built:

1. Number format and validation have no place on a name. A block that shows a name holds them in its own
   properties. Until then an input for a name is a plain text field: no date, no percentage, no list, no
   slider.
2. Increment, reset to the opening value, scenarios and the comparison with a baseline work on cells only and
   refuse a name without a cell.
