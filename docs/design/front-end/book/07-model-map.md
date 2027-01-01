# Part VII. Model Map

Clusters: `CL-07-01`–`CL-07-12` · Governing decisions: `D-03`, `D-59`–`D-64` · Mockups: [Pro 21 F04](http://127.0.0.1:8720/p21/model-map.html#F04), [Pro 21 M01](http://127.0.0.1:8720/p21/model-map.html#M01)–[Pro 21 M05](http://127.0.0.1:8720/p21/model-map.html#M05), [Pro 21 S08](http://127.0.0.1:8720/p21/storyboards.html#S08), [Pro 21 S09](http://127.0.0.1:8720/p21/storyboards.html#S09), [Pro 21 O04](http://127.0.0.1:8720/p21/workbook.html#O04)

---

## 7.0 The modelling canvas (28 December 2026)

Govert, 28 December 2026: "It should be a different world in the same universe. Again, do research about these modelling environments, get the time director easy to set up, figure out how feedback systems should be presented... Logging and charting hooked into ports for debugging and oscilloscoping, Geek out a bit, but keep it honest on top of the spreadsheet engine."

This section says what the Model map is, for a workbook of any size. There is one canvas (Govert, 28 December 2026: "clean up the two maps"). Where this section and an older one differ, this one holds.

**The rule.** Everything on the canvas is a cell, a name, a formula or a setting that Excel has, and the panel beside it names each one. The view writes formulas and draws values. It calculates nothing: only the engine does. A scope draws what the engine answered.

### What other environments taught

| Environment | What people use it for | Taken over, or not |
|---|---|---|
| Simulink | Blocks, wires, a run bar, scopes; a circle needs a delay block, or a solver iterates it. [Algebraic loops](https://www.mathworks.com/help/simulink/ug/remove-algebraic-loops.html), [signal logging](https://www.mathworks.com/help/simulink/ug/signallogging.html), [conditional breakpoints](https://www.mathworks.com/help/simulink/ug/conditional-breakpoints.html) | The two kinds of circle, the scope on a port, a condition that stops the run. Its help warns that a delay changes what the model does; so do we. |
| Vensim SyntheSim | Every constant can be changed while small graphs stand in the diagram. [SyntheSim](https://www.vensim.com/documentation/synthesim.html) | The small line in each stock, and inputs that act while the model runs. |
| Stella | Loops are found and listed, not drawn by hand. [Loops That Matter](https://arxiv.org/abs/2006.08425) | The list of loops with their direction. Not the ranking by dominance: we tell only what the formulas show. |
| LabVIEW | A probe on any wire, and a feedback node. | A probe is one press on a port. |
| Ptolemy II | A director decides what time is for the model. | One time bar for the whole model, which says what kind of time it has. |
| Oscilloscopes | Trigger, hold, span, one signal against another. | All four. |

People complain of three things in these tools: wires that cross when a model grows, errors that don't say where they come from, and settings of time hidden in a dialog box. So the blocks place themselves, a circle is named and drawn, and time is set in one bar that is always there.

### Time

The bar above the canvas is the time director. (D-63 retired that word for labels on the screen; the bar is named Time there.)

- Without a clock it says that the whole model is one calculation, and offers **Add time**.
- **Add time** writes a worksheet named Time: the clock, its speed, the size of a tick, whether it runs, the condition that stops it, steps by hand and starts again. The clock is `=RTD("DnaCalc.Clock",,"Model <when it was made>","tick",…)`. Everything else is ordinary.
- Excel and DNA Calc have the same clock. The counting is one library, `calc-clock`. DNA Calc has it compiled in, on every system, and answers that name before it looks in the registry. For Excel it is in a small add-in, `DnaCalc.Clock.xll` (`calc-clock-addin`), an RTD server that registers itself for the current user when Excel opens it; the Windows installer writes the same entry. One Excel has one clock for all its workbooks, so each model's formula has a name of its own.
- A tick is given out only when the one before it was taken. Excel fetches live data once in two seconds unless it is told otherwise, and a register that misses a tick would hold a wrong value. For the same reason a step while the clock runs only stops it.
- With a clock the bar has Run or Pause (`R`), Step (`S`), Start (`0`), the time and the tick, the speed up to 20 ticks a second, the size of a tick, and **Stop when**: a formula such as `Level < 10`. The clock's own formula reads that cell, so the engine stops at the tick where it holds, and a macro or Excel would see the same.
- Every button is an entry in a cell of that sheet, so Undo takes it back. Undo doesn't take back the tick itself: time that has passed stays passed.
- An opened model goes on from the tick it was saved at. Another size of a tick starts it again, because the steps so far had the old size.
- A clock that a workbook brought with it is recognized by its formula and gets the same bar, without the controls it has no cell for.

### What remembers

A cell in Excel holds no past. A block that has to is two registers that take turns:

| Cell | Formula |
|---|---|
| `Level` | `=IF(Time.Tick=0,Level.Start,IF(ISODD(Time.Tick),Level.Even,Level.Odd))` |
| `Level.Odd` | `=IF(ISODD(Time.Tick),Level.Next,Level.Odd)` |
| `Level.Even` | `=IF(ISODD(Time.Tick),Level.Even,Level.Next)` |

On an odd tick the odd register takes the next value while everything reads the even one, and the other way round. Within one tick nothing reads what is being written, so the result is the same in any order of cells and however often the tick is calculated again. It was tried on the engine with three orders of cells and 60 ticks: no wrong value. It needs iterative calculation, because each register reads itself, and at least two passes; the view turns it on with 100 passes and a maximum change so small that it stops only when nothing changes. The person edits `Level.Next` and `Level.Start` only.

- A **stock** is such a block whose next value is itself and a sum: `=Level+Time.Step*(Inflow-Outflow)`. It is drawn with a full double edge, and says what it gains.
- A **memory** shows what a formula gave one tick ago. It is drawn dashed, with z⁻¹.
- **Make it remember** (`M`) turns a value into a stock and a formula into a memory. **Make it forget** is the way back.

### Feedback

There are two kinds and they never look alike.

| | One round takes a tick | Within one calculation |
|---|---|---|
| Where | The loop passes a stock or a memory | No block of the loop remembers |
| Drawn | A full wire in the color of time, running back below the blocks | A red dashed wire, back below the blocks |
| Told | Reinforcing (R) or balancing (B) | The same, and how the calculation ended: settled after so many passes, or not settled and how much a value still changed |
| When Excel's iteration is off | Nothing: the workbook has it on for its registers | "A circle that Excel does not calculate", with two ways out: **Repeat until it settles**, or let one of the blocks remember |

The two ways out are different models, and the text says so. Repeating looks for values that agree with each other. Remembering makes the circle a history.

R or B comes from the engine. It calculates each formula of the loop twice more, with the value before it a little higher and a little lower, and says whether the result went up, went down or stayed (`WorkbookQuery::Responses`). Nothing in the workbook changes. Every function is covered, because it is the engine's own calculation. Where a formula does not respond at the present values, the loop has a question mark. It never tells which loop is stronger.

A filled formula in which each cell reads the one before it, such as a running balance, is a third kind: one round takes a row or a column. It is no circle, and it is listed as such.

### Ports, scope and log

- The dot on the right edge of a block is its port. A press puts its value on the scope (`O` for the chosen block); a drag draws a wire. The end of a wire starts the reader's formula in the line above the canvas, and nothing changes before Enter.
- Every value on the canvas is recorded from the moment the view is open, so a port that goes on the scope later has its past already. A recording lives with the window and is not in the workbook. **Keep on a worksheet** writes it there, with a chart.
- The scope has up to eight channels, each on a strip with a scale of its own. Two scales never share a strip. **X against Y** draws the first channel against the second. **Log** has the numbers in full.
- **Trigger** starts the picture where channel 1 rises or falls through a level, with a tenth of the screen before it. **Hold** lets the picture stand still while the model goes on. **Run before** draws the run before this one behind it, faint, so a change of an input is a comparison.
- A tick that the window did not see is counted and told, not drawn over.
- The scope is dark in both themes: it is an instrument.

### The canvas

Blocks place themselves from left to right in the direction of the wires. A block that a person drags stays there; the workbook keeps that as a view document that Excel ignores, and **Tidy up** clears it. The canvas has no Name Box, formula bar or sheet tabs, because everything is typed in its own line. An empty workbook offers three models that run: a thermostat with a late sensor, foxes and rabbits, and interest on the average balance (a circle without time).

### Workbooks of any size

A workbook with up to 150 formulas is drawn whole. A larger one has three levels, all on the same canvas with the same blocks, wires, scope and panel:

| Level | Blocks | Opened by |
|---|---|---|
| Workbook | One for each worksheet, with how many formulas it has and which errors | The start. A workbook with one worksheet in use starts at that one |
| Worksheet | Named cells, single formulas, filled formulas as one block each with a small line of their values, tables, and what they read from other worksheets | Double-click, Enter or ⤢ on a worksheet |
| A part | The same, for a table, a region or the range that is selected | The same on a region or a table |

- **A filled formula is one block**, however many cells it has. It is one idea, and Excel's users fill it as one.
- A worksheet with more than about 60 blocks is folded into regions: cells that stand together. Each is a block that opens. When that is not enough, the first 120 are drawn and a line says how many are left.
- A block without a name takes the text beside or above its cells as its caption, with the address after it. It is what a person would call it.
- What feeds nothing and is fed by nothing stands in rows below the model, so that it does not stretch it.
- The path above the canvas says where you are and leads back. The panel lists every worksheet, what the chosen block reads and what reads it.
- The time bar stays with the whole model. A part shows it when the clock is in that part.
- A picture never says less than it knows: errors in a folded block are told on it.

### Not done

- More than 20 ticks a second, or a run of a thousand ticks at once.
- Sensitivity runs over many values of an input, and which loop dominates.
- A scope that records while another view is on the screen.
- Groups of blocks that a person makes and names.

---

## 7.1 Sheet-Truth Schematic and Three-Stage Rollout (`CL-07-01`, `CL-07-05`, `D-62`)

**Model map** (`dna-view-map`, `Ctrl+Alt+4` / `Alt+Shift+4`) gives Lee (modellers, engineers, systems thinkers) a hierarchical block-and-wire schematic over the exact same Excel workbook—leveraging first-class Defined Names in `calc-doc`/`calc-engine` (including Excel's native support for dotted names like `Store.Stock`) so every box, port, and wire reflects real sheet formulas (`R-21`) `[FRAMING-0010, FRAMING-0106, FRAMING-0109, P19-CARBON-0192, P19-FABLE-0085]`. Pressing `Ctrl+Alt+0` / `Alt+Shift+0` opens the **Classic Companion** grid beside the map sharing selection and the Formula Bar so edits in either pane update the other live `[P19-FABLE-0081]`.

To prevent accidental corruption of positional relative/mixed `$` references, Model map ships in **three disciplined stages** (`D-62`) `[FRAMING-0065, P19-FABLE-0220, P19-NEON-0104]`:

1. **Stage 1 — Architectural Reader:** Hierarchical levels (`Sheet Groups -> Sheets/Districts -> Blocks/Runs -> Named Ports`), semantic zoom, live port values, exact `"x of y references accounted for"` footer (`R-48`), keyboard-accessible **Connections list**, and click-to-inspect `[FRAMING-0065, P19-FABLE-0220, D-62]`.
2. **Stage 2 — Named-Port & Explicit Single-Operand Rewiring (`S08`, `R-30`):** Dragging an existing wire endpoint (or pressing `W`) rewrites unambiguous named ports (`MyCell.Input1 = Other.Out`) or a targeted operand on a single cell (`Stock!H15 =IF(G15<$B$8,$B$6,0) -> =IF(G15<$B$5+$B$8,$B$6,0)`) via `ModelChange::ReplaceReference` through the before/after Preview Seam; multi-row positional A1 blocks refuse raw drag-wiring gently, ambiguous multi-operand formulas open `F2` operand selection (`R-54`: clicking a box while editing inserts its address), and **unwiring inside a compound formula NEVER silently substitutes `0`**—requiring an explicit user replacement edit `[P19-FABLE-0078, P19-FABLE-0466, P19-GPT-0260, P19-NEON-0104, P21-0067, D-62]`.
3. **Stage 3 — Blank-Paper `name = formula` Authoring (`CL-07-02`, `D-59`, `R-22`, `R-51`, `C-28`):** Typing `Store.Initial = 400` (or using `I`/`B`/`G`/`S` starter actions) allocates a two-column (`label` + `value`) row on the active visible sheet bound to a workbook-scoped dotted Defined Name (with a Preview Seam option to pick another sheet/cell or sheet-scoped template names, and offering to create empty boxes for undefined referenced names)—never hidden names (`D-13`) and never blank-sheet Name-Manager ghost workbooks (`Carbon Push-back`) `[P19-CARBON-0036, P19-CARBON-0112, P19-CARBON-0118, P19-CARBON-0193, P19-FABLE-0074, P19-FABLE-0075, P19-FABLE-0234, P19-FABLE-0463, P19-NEON-0033, P19-NEON-0266, D-59]`.
   - Built 2026-12-23: the line above the map takes `Name = value or formula`. A new name makes a box (label, value and workbook name on the visible sheet), and a name or address that exists changes its cell. Names that formulas read and the workbook lacks stand on the map as dashed boxes that start their line. `N` goes to the line, `F2` puts the chosen box in it, `Delete` removes the box with its name and label. A changed name renames the box, and the formulas that read it follow. With nothing typed, undo and redo in the line are the workbook's own. A line sent before the last one is done waits for its turn.

---

## 7.2 Ports, Hierarchy, Navigation, and Bounded Sheet Excerpts (`CL-07-03`, `CL-07-04`, `CL-07-10`, `D-60`, `D-61`, `D-64`)

See [Pro 21 F04 — Stock period model map](http://127.0.0.1:8720/p21/model-map.html#F04), [Pro 21 M01 — Hierarchy drill-down](http://127.0.0.1:8720/p21/model-map.html#M01), [Pro 21 M03](http://127.0.0.1:8720/p21/model-map.html#M03)–[Pro 21 M05](http://127.0.0.1:8720/p21/model-map.html#M05).

- **Dotted-name ports, line styles, & typeable qualifiers (`D-60`, `R-48`, `R-49`):** Real sheets, tables, and Defined Names (`MyCell.Input1`, `MyCell.Result`) draw with **solid** borders, whereas inferred blocks and dotted-prefix groups draw with **dashed** teal frames and guillemet labels (`‹Revenue›`) `[FRAMING-0104, P19-FABLE-0147, P19-FABLE-0460, P19-FABLE-0461]`. Nodes expose live port values, a **Source** toggle showing exact Excel syntax, and typeable, screen-reader-speakable qualifiers (`Stock[prev]` or `Prev.Stock`—never non-typeable Unicode superscripts like `OnHand⁻`) `[P21-0065, D-60]`.
- **Hierarchy, wheel pan vs. `Ctrl+Wheel` zoom, & `M05` sheet excerpts (`D-61`, `D-64`, `R-33`):** Plain mouse wheel pans/scrolls the canvas while **`Ctrl+Wheel`**, `+`/`-`, and toolbar `Zoom`/`Fit` execute semantic zoom (`D-61`); `Enter` drills into composite groups (`Stock › Replenishment › Day 5`, preserving selection and parameter rail) and `Esc`/breadcrumbs step out without inventing Excel scope (`R-33`) `[P19-GPT-0043, P19-GPT-0263, P21-0066, D-61]`. At scale (`Inherited`, `M03`–`M05`), Model map opens at `<=60` calm sheet/group boxes (hard auto-layout cap `200 nodes / 400 edges`), stacks identical monthly sheets (`Jan…Dec · 12 alike`), folds dense sheets into exact L2 R1C1 formula runs with 100% coverage accounting, and supports Pro 21's opt-in **bounded geometry-preserving sheet excerpt (`M05`)** (`7 of 1,000 rows × 12 cols` with boundary ports and fingerprint check) `[P19-FABLE-0046, D-64]`.

---

## 7.3 Period Lags vs. Iterative Cycles vs. Ticked `z⁻¹` Clocks (`CL-07-06`–`CL-07-09`, `D-03`, `D-63`)

See [Pro 21 M02 — Stock (ticked) RTD clock](http://127.0.0.1:8720/p21/model-map.html#M02) and [Pro 21 S09 — Check Stock in Classic](http://127.0.0.1:8720/p21/storyboards.html#S09).

Grounded in Owner Ruling #3 (`D-03`), Pro 19 Push-back #1, and the OxCalc `W048` circular-reference observation ledger `[FRAMING-0053, FRAMING-0079, P19-GPT-0088, P19-GPT-0096]`, Model map **strictly separates three structures visually and by type** (`R-32`, `R-50`) `[P19-GPT-0262, P21-0064]`:

| Structure | Backing Excel Mechanism | Map Notation & Honesty Rule (`D-03`, `D-63`) |
|---|---|---|
| **1. Period-Row / Column Lag** | Acyclic prior-row/column ref (`Stock!H15` day 2 -> `C18` day 5 via `INDEX`, or `Balance[prev]`) | Solid wire carrying period-lag pill **`[t-1]`** / **`3-day lag`** `[FRAMING-0140, P19-FABLE-0147, P19-GPT-0022]`. |
| **2. Within-Calculation Iterative Cycle** | Circular SCC solved within one recalc (`Stock!B8 =0.5*(B8+B7)`, `Iterate=ON`, `Max 100`, `0.001`, `C-10`) | Double-dashed **Iteration Enclosure** (`Iterates · Max 100 · tol 0.001`)—**never labelled a time delay** (`z⁻¹` drawn on a pass-read only where `C-21` confirms last-pass semantics); closing a loop with Iteration OFF opens a non-modal 3-way choice at the box (`R-52`) `[P19-CARBON-0216, P19-FABLE-0076, P19-FABLE-0077, P19-FABLE-0462, P19-FABLE-0464, P19-GPT-0022]`. |
| **3. Clocked Per-Tick Delay (`z⁻¹`)** | Confirmed RTD clock (`=RTD("DnaCalc.Clock",,"Stock","tick")`, `MaxIterations=1`, `Prev.*` state) **or** valid macro-ticked runner (`Calculate` + state step) | Source clock block (`Run`, `Pause`, `Step`, `Rate`, `Reset`) + **`[z⁻¹ · per tick]`** delay mark (`M02`, `A02`, `I03`) `[FRAMING-0111, FRAMING-0141, FRAMING-0142, FRAMING-0168, P21-0068]`. |
| **4. Unconfirmed / Ambiguous Cycle** | Self/mutual reference lacking confirmed clock or host guard profile | Labelled **`Unknown`**, refusing to assume once-only tick delivery `[P21-0064, P21-0071]`. |

**Excel runtime honesty (`P21-0069`, `P21-0070`) & plain chips (`D-63`):** Because Excel's `RTD.ThrottleInterval` defaults to `2,000 ms`, edits trigger recalculation, and `Application.MaxIterations` is Application-scoped (making 100-iteration period `Stock` and 1-iteration `Stock (ticked)` distinct calculation profiles), file formulas alone are treated as *candidate clocked* until paired with a confirmed host/provider profile `[P21-0069, P21-0070]`. Harmonising the `names-in-motion` and `watershed` sketches into Strand v0.2 retires academic `"Director"` labels in favour of **plain Excel calculation chips** (`Auto`, `Manual`, `Iterates · Max N`, `RTD clock`, `Macro-ticked`, `Data table`) and routes live tick plotting to the shared dockable **Inspector `Live` / `Watch`** panel (`D-63`) `[P19-CARBON-0017, P19-FABLE-0159, P19-NEON-0019, D-63]`.

---

## 7.4 Controls, Ripple, Keyboard Accessibility, and Schematic Printing (`CL-07-11`, `CL-07-12`)

Adding a Slider on a map box previews creating a standard linked Excel Form Control (`Commit on release` so iterative models tick once) `[P19-FABLE-0079]`. Topological dependency-explanation ripples (`<=140–400 ms`) collapse to instant highlights under `prefers-reduced-motion` (`R-29`) `[P19-NEON-0219]`. Every box, group, port, and wire action (`Arrows`, `Ctrl+[`/`]`, `Enter`/`Esc`, `W`, `Tab`) is keyboard- and screen-reader-accessible (`R-53`, `R-30`) via `dna-view-map`'s semantic node/port ARIA tree `[P19-FABLE-0084, P19-FABLE-0465, P19-NEON-0220]`. Pressing `Ctrl+P` (`O04`) renders a crisp A4 landscape **Engineering Schematic Sheet** with Strand title block, exact `"x of y accounted for"` coverage stamp, cross-page connector tags when tiled, and an optional Defined-Name Formula Schedule `[P19-CARBON-0097, P19-FABLE-0200, P19-NEON-0089]`.
