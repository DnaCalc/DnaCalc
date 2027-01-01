# Make a view of your own

For a person or an agent who wants to change how DNA Calc looks and works, up to a view as rich as the Model map or What-if. It says which of
four ways fits, how far each one goes, and how to do the largest one in a fork. DNA Calc is MIT licensed: forks are welcome.

## 1. Which way

Ask what is new in what you want.

| What is new | Way | You write | Needs a build |
|---|---|---|---|
| Colours, density, bars, menus, keys, which panels show, commands in a row | **A document**: a skin, a view or an arrangement | JSON | no |
| A page of inputs, results and tables over cells of the workbook | **A document**: a page | JSON | no |
| A picture or a way of working that no block has | **A view in a fork** | Rust, in a crate of its own | yes |
| Another program altogether: a terminal, a phone, another language | **A window over the contract** | anything that speaks JSON | your own |

There is no way to load a stranger's view as a plug-in, on purpose: see section 6.

### How far a document goes

A document arranges parts that exist. It can choose which blocks and pages stand where, what the bars and menus hold, what the keys do and how it all
looks. It travels in a workbook, a wrong one is refused with a reason, and nothing in it can run. `dnacalc skin blocks` lists the parts,
`dnacalc skin schema dna.view/1` prints what may be written, and `dnacalc skin validate file.json --workbook book.xlsx` checks it. The
[skinning guide](skinning/index.html) has examples of each kind.

It has no word for a shape, a drag, or a question to the engine. The Retro look of the Grid is a document of 1,000 lines, most of them its menus and bars.
The Model map, the Notebook and What-if each are 2,000 to 6,000 lines of Rust. That is the border: **a document changes where things are and how they
look; a view changes what can be seen and done.** If you find yourself wishing for a condition, a loop or a coordinate in the JSON, you want a view.

Do take the document as far as it goes first. The best result is often a view made in a fork that a document then places beside other blocks.

## 2. What a view is

A crate `apps/dna-view-<name>` with one public function, `install(registry)`. It knows three things:

- **`calc-skin`**, the contract: what can be asked of a workbook and what can be changed. All of it is listed in the
  [contract reference](../generated/calc-skin-contract.md).
- **`dna-kit`**: the session (selection, summary, undo), helpers for changes, blocks, dialogs, charts, icons, formula fields.
- **Leptos**, which draws. `apps/dna-strand` has the colours, as `--dna-…` properties.

It doesn't know the engine, the host, a file or another view. `tools/xtask/architecture.json` holds that rule and the check enforces it.

Three rules make a view honest:

1. **A view calculates no result.** If it needs a number that isn't in a cell, the engine works it out: `EvaluateDraftPart` for a formula that is in no
   cell, `Trials` for other inputs, `Responses` for which way a result moves. What a view may work out is geometry.
2. **A view reaches data only through the workbook.** It opens no file, database or address.
3. **A change is a batch.** It has a name, it is one step of Undo, and it can be refused. Show the refusal.

## 3. Make one

What-if is the worked example: the newest, the smallest of the rich ones, and in one crate. Its design is in
[WHAT_IF.md](../design/front-end/WHAT_IF.md).

### Look before you write

- Read the design note of the view nearest to yours: [Model map](../design/front-end/book/07-model-map.md),
  [Board](../design/front-end/BOARD.md), [What-if](../design/front-end/WHAT_IF.md). They say why, which code can't.
- Read [the names of the screen's parts](../design/front-end/UI_MODEL.md). It has the rule for where a button goes: by what it acts on. A
  view has one row of its own at most, and none when it is empty.
- Write down what a person sees with an empty workbook, with a small one and with one of forty worksheets. Most weak views are weak there.

### The crate

| File in `apps/dna-view-whatif/src` | What it holds | Copy the idea |
|---|---|---|
| `lib.rs` | the block, its commands and keys, what Esc does, the composition | yes, nearly as it is |
| `model.rs` | rules without any screen: ranges, scales, how a line is cut, how text is read | tests run here, in a second |
| `asking.rs` | one question at a time; while a mark is dragged, the newest question waits and older ones are never sent | for anything that follows the mouse |
| `reading.rs` | what is asked, from which signals, in which order | |
| `state.rs` | the person's choices, kept in the workbook's view document and tied to cells by anchors | so that they survive an inserted row |
| `picture.rs`, `field.rs` | drawing with SVG | |
| `table.rs`, `answers.rs` | the same model as a table, with answers in sentences | two blocks over one state |
| `ranges.rs`, `sure.rs` | a table of the workbook that the view reads and writes; many runs of the model, and what is counted in them | for a view that keeps its data in cells |
| `edits.rs` | every change of the workbook, in one place | yes |
| `start.rs` | what an empty workbook offers | yes |

A view belongs to the workbook, and a workbook can have several of it: two boards, each with its own list. `dna_kit::kept` does this for you. Say
once what your documents are, `const MINE: Kept = Kept { view: ID, schema: 1, noun: "My view", copies: true }`, then read `MINE.open(session)`, write
with `MINE.keep(..)` and put `kept::switcher(session, MINE)` first in the view's row. It has the list, New, copy, rename and delete, each a step of
Undo. Your part is to forget what the window held when another document opens: see `follow` in `state.rs`. Think about what a new, empty one shows. If it needs a
choice first, ask for it on a page with your proposal filled in.

The least that shows something:

```rust
pub const ID: &str = "my-view";

const COMPOSITION: Composition = Composition {
    id: ID, title: "My view", profile: "excel-365-win-en-us",
    layout: ViewLayout { stage: &[ID], strip: StripContents::General, contributions: &[], ribbon: false, own_entry: true },
    key_tips: None, panel: None,
};

pub fn install(registry: &mut Registry) {
    let mut spec = BlockSpec::new(ID, "My view", &[Region::Stage]).example(json!({}), json!({}));
    spec.props_schema = props(&[("label", "string")], &[]);
    registry.block(spec, |part| view(part).into_any());
    registry.compose(COMPOSITION);
}
```

If you begin with a copy of another view, give new names to all of it: the ID, every block, every panel and every command, for example with
`acme.` before each. Two views with one name compile, and then the window stops at the start with a text such as "Block model-map is
registered twice".

`own_entry: true` means that the view has no formula bar row or sheet tabs around it. With `false`, the window draws them.

### Where it is registered

Without these it does not run:

1. `Cargo.toml` of the workspace: the new member.
2. `apps/dna-calc-preview/Cargo.toml` and `src/bin/dna-calc-preview-web.rs`: the dependency, and `dna_view_….install(&mut registry)`. **This line is
   what puts it in DNA Calc**, in the browser and in the desktop app, which show the same page.
3. `apps/dna-calc-preview/web/css/<name>.css`: its styles. All files of that folder are bundled. The page refuses `style="…"` in markup; use
   classes, attributes, or `style:name=`.

For our checks, in this order:

4. `apps/dna-shell/Cargo.toml` and `tests/page/mod.rs`: the same line for tests with a page.
5. `tools/xtask/architecture.json` and the two lists in `tools/xtask/src/arch.rs`: what the crate may not use.
6. `apps/dna-skin-runtime/src/skin.rs`, `AFTER_GRID`: only if its place in the menu matters.
7. `DNACALC_WRITE_INSTALLATION=1 cargo test -p dna-shell --test session the_command_line_knows`, then
   `cargo xtask skin-reference --write`. They write the lists of blocks and commands that `dnacalc skin …` and the catalogue show.

### When the contract lacks a question

First look whether a formula can answer it: `EvaluateDraftPart` takes any formula, and the Board gets its lanes, counts and totals from one. If not:

1. Add the variant in `crates/calc-skin/src/query.rs` or `workbook.rs`, and a line in `ADDED` of `contract.rs` with the next minor version.
   Older windows then never receive what they can't read.
2. Answer it in `crates/calc-skin-host`, with a budget. An answer that would take too long comes back short and says so.
3. `cargo xtask contract-reference --write`.

What-if needed three questions and two changes. A question that says something general ("which results do these inputs move?") outlives the view. A
question that is the view's screen in disguise doesn't.

A fork that adds to the contract parts from ours at that point. Prefer to offer that piece to us: we take a general question sooner than a view.

### Try it, look at it

```
rustup target add wasm32-wasip1
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 DNACALC_WEB_PROFILE=dev \
  cargo xtask app bundle classic-preview --out target/page   # 10 to 20 minutes the first time, then a few
cargo build -p dnacalc                                       # the server is a program of its own
target/debug/dnacalc serve --assets target/page              # prints an address for your browser
cargo xtask app play classic-preview apps/dna-calc-preview/tests/scenarios/map-tank.txt
```

`app play` takes a text file of what a person does (`view Model map`, `click "Add"`, `type "4*850"`, `expect "3400"`), does it with a real pointer and
keyboard, and writes a page with a picture of every step. **An agent should use this before anything else: write the scenario of a first visit, play
it, and look at the pictures.** Compiling says nothing about a view.

Then ask of each picture: Can a newcomer say what it shows? What is the first thing to press? Does it hold with an error in a cell, a long
label, a narrow window, the dark theme, the keyboard alone?

## 4. Traps that cost us time

- After a commit the receipt comes before the new picture. Use `dna_kit::changes` (`submit`, `after`, `in_turn`), not a timer.
- Some changes must be a batch of their own: a new worksheet, a table, a chart. `in_turn` does them one after another, each a step of Undo.
- What waits in an `Effect` that a press created goes when that part of the page goes. A page that closes itself and then saves has lost the save.
  `changes::soon` runs at once when it can.
- `session.mounted` belongs to one place where the view stands and `session.local` to the window. The same view may stand twice.
- Ask at the newest state only. A question for each movement of the mouse fills the queue, and the picture runs behind.
- A signal that is set to an equal value still wakes its readers. Put a `Memo` between.
- A label is not always beside its number. A year above a column is a heading, and so is the text above that.
- Take the text of a value from the engine (`Shown`). Formatting it yourself will differ from the cell.

## 5. Keep the fork current

See [KEEP_A_FORK.md](KEEP_A_FORK.md).

## 6. Why there are no plug-ins for views yet

A plug-in needs an interface that doesn't change for years. `dna-kit` changed for each of the last three views, because each needed something new: a clock
and scopes, a draft of a formula, many states at once. Freezing it now would freeze the wrong thing. And a view sees the whole
workbook, so a stranger's view needs the trust that an add-in needs.

The first step exists: a signed extension draws one component in a worker without access to page or network, from values that it was given
([architecture, section 9](../design/front-end/SKIN_ARCHITECTURE.md#9-the-extension-boundary)). Live Tree is made so. It is right for a gauge or a chart, and too narrow for a view, because
it can't ask questions. When several forks have made views and wanted the same things from `dna-kit`, that list is the plug-in interface.

## 7. A window of your own

If the page itself is in your way, leave it. `dnacalc serve` answers the contract over a WebSocket on the local machine, as JSON, with
Hello and Welcome to agree on a version. `dnacalc tui`, the spreadsheet in a terminal, is a complete second window over the same contract
([how it is made](../design/front-end/TERMINAL_APP.md)). You get the engine, undo and files, and draw everything yourself.
