# Formula Explorer: the calculator brain on show

Design rounds for bead dc-vyvpr (owner request 2026-12-01). Design only; nothing here is built yet.

**Owner's brief.** Make and present the Formula Explorer in more fun ways, educational or otherwise. Make it useful, memorable, and a real test of add-in integration, formatting and presentation. Draw on the ingenuity of Excel formulas, the best of UX and psychology, Tufte, and modern "AI slopfest" style. The goal is a celebration of Excel without the grid and without the dependency tree: "the calculator heart without the spreadsheet brain", or, as the owner put it a minute later, "the calculator brain without the spreadsheet body".

**How the rounds ran (2026-12-02).**
1. The coordinator's own take.
2. Three independent idea rounds, each through one lens: teaching and discovery; Tufte, UX and psychology; spectacle and stress tests. Together they produced 36 ideas, which were merged into a shortlist of 19.
3. A careful Gemini Neon xhigh critique of that shortlist against the code, done read-only.
4. This synthesis.

The working files are under `codex-runs/fx-fun/`.

## The framing we keep

We keep the second phrasing. The formula language is the brain: it reasons about types, failures, shapes and numbers. The grid is the body: place, layout, wiring and persistence. The Formula Explorer is where you **watch the brain think**:

- a formula unfolding;
- an error travelling through a calculation and being caught;
- an array taking shape;
- a number showing its 15 visible digits and its 64 real bits;
- a format code turning that number into typography.

None of this needs a grid or a dependency tree.

What is ingenious about Excel formulas, and what the Explorer should celebrate:

- **Coercion** in every operator: `"1"+1`, `TRUE*1`, `--"3"`, `"a"&1`.
- **Dates as numbers wearing a format**, including the 1900 leap-year bug kept on purpose.
- **Errors as values** that flow through and can be tested.
- **Dynamic arrays** as relational algebra in disguise.
- **LET and LAMBDA**, which make Excel the most-used functional language on earth.
- **Fifteen displayed digits over a binary double**, with its quirks.
- **Five hundred functions** as a vocabulary.
- **Format codes** as a mini-language for typography.

## Rules every idea obeys

- **Values only.** There is no sheet, no Range and no Caller. Refusals say "needs a workbook: open in DNA Calc".
- **The engine never does more than Excel.**
  - Every number, step, error path and formatted text shown is what Excel computes or exposes.
  - "Exposes" means the Evaluate Formula dialog, F9 on a selected part of the formula, the documented format codes and conditional formatting rules, and the documented C API for add-ins.
- **Presentation may be inventive; semantics may not.**

### Corrections from the critique

The Neon critique checked the shortlist against the code and corrected two premises:

- **The engine has no step trace today.**
  - `EvaluationObserver` records only call targets, INDIRECT references and the final outcome.
  - `EvalStep` is a scheduler suspension, not a trace.
  - The existing "parts" view re-evaluates sub-expressions on their own. That is dishonest for anything lazy or volatile: it re-rolls RAND, runs IF branches Excel skips, and refuses LAMBDA parameters.
  - So an honest Evaluation Ribbon needs a new single-pass span/value/branch trace in calc-fml that follows Excel's evaluation order.
- **Coercion tags drawn on the formula are not something Excel exposes.** They are dropped. What stays is the value and type of each part, which F9 and Evaluate Formula do show.

Further corrections:

- **REDUCE never shows its intermediate accumulators** in Excel, so no view may draw them. SCAN does produce them, so a view may show SCAN's.
- **Several error values cannot be produced** in a values-only host: `#SPILL!`, `#NULL!`, `#FIELD!`, `#BLOCKED!`, `#BUSY!`, `#CONNECT!` and `#GETTING_DATA`. The Error Zoo says so honestly.
- **Formula Golf** cannot judge answers with `=`, because `#N/A=#N/A` is `#N/A`, `=` ignores case, and it ignores shape. It needs an explicit judge formula (EXACT plus an error check plus a shape check), or the existing test verdict.

### Engine gaps the critique found (each becomes a bead)

- **Recursion depth.** `MAX_CALL_DEPTH = 64` in `calc-fml/src/eval/run.rs` caps recursive LAMBDA far below Excel. The critique estimates Excel's limit at about 4,094–5,460; dc-unljy has a recorded VBA recursion depth (Sub 2,557), not a LAMBDA figure. Recursive gallery plates and the LAMBDA Dojo would hit this cap. It is a fidelity bug in its own right.
- **Trial settings.** `Trial` (calc-skin `formula.rs`) has no `date_1904` and no legacy (pre-dynamic-array) formula form, although `Session` supports both. The environment bar and the dates material need both.

## Ranked

Each idea gives what the user sees, why it lasts, what it tests, and its cost.

### Build first

**1. Format and Conditional Formatting Lab.**
- *What you see:* one value shown through many format codes side by side, as a type specimen. The section that applied is lit, the `[Color]` tokens are drawn in their colours, and a challenge mode asks for a target look ("show 1234567 as 1.2M"). A Rule Lab applies conditional formatting over a spilled result: data bars, colour scales and icon sets, with precedence and Stop If True.
- *Why it lasts:* analysts fight format codes and CF rules every week.
- *What it tests:* the format oracle (10,199 of 10,260 Excel rows already match) and `cf.rs`, which already computes data bars, colour scales and icon sets but has only 4 rules wired into the skin.
- *Cost:* low to medium. The needed wiring is the matched section index, `FormatColor`, `CellLook`, and the full CF rule set.

**2. Number Microscope** (with Compare and an environment bar next).
- *What you see:* any number shows Excel's 15-digit display, the stored double to 17 digits, its IEEE bits and its neighbours one ulp away. The famous cases are one click away: `0.1+0.2`, `1-0.9-0.1`, and Excel's near-zero snap.
- *Next:* Compare mode puts two formulas side by side (XLOOKUP and INDEX/MATCH) and reports equal, equal within ulps, or different. The environment bar switches 1900/1904, locale separators and legacy formula form.
- *Why it lasts:* it makes DNA Calc's bit-exact parity visible in one glance.
- *What it tests:* display rounding, the near-zero snap boundaries, and IEEE round trips.
- *Cost:* low, because `bits` are already on the wire. Internal Q0.64 steps stay out of the "what Excel shows" layer.

**3. Add-in Cabinet and Stage.**
- *What you see:* loaded `.xll` and `.xlam` functions appear as a drawer of new words with their provenance. A stage shows a call crossing the boundary: the argument types arriving as the documented XLOPER12 types, the return value, and the coercion. Refusals are shown as part of the story. A few demo add-ins of our own make the boundary visible: a sparkline, a QR grid, a colour mixer, and a ticking clock through RTD.
- *Why it lasts:* a REPL and workbench for add-in authors. Nothing else on the market does this.
- *What it tests:* the full XLL boundary, VBA values-only refusals, crash and reload, and RTD on the desktop.
- *Cost:* medium to high. It needs a per-call marshalling trace in the XLL host and the demo add-ins. Native `.xll` and RTD are desktop-only; the browser shows VBA functions and an honest "not available here".

**4. Evaluation Ribbon with Error Flow.**
- *What you see:* the formula set large, with each part's value and type written beneath its characters, like an interlinear gloss. Arrays show as a mini-table. A step control walks the parts in Excel's own order, as Evaluate Formula does. When the result is an error, a thin line runs back to the part that produced it, and branches Excel skipped are greyed out.
- *Why it lasts:* it is the signature view of "watching the brain think".
- *What it tests:* lazy evaluation order, LET scoping, single-pass versus F9 parity, and error propagation.
- *Cost:* high. It needs the new calc-fml trace hook described above, which also retires the dishonest re-evaluating parts view.

**5. Scrubbable literals and argument sweeps.**
- *What you see:* drag any number in the formula and everything recomputes as you drag. A Sweep turns one argument into a range and draws small multiples or a curve of the result, such as PMT against rate. Excel's own error regions and rounding cliffs show as features of the curve.
- *Why it lasts:* it is the instrument feel; you sense a function's shape in seconds.
- *What it tests:* re-evaluation throughput, numeric edge behaviour, and the preview-safety rule for add-in functions, which must not run unprompted while dragging.
- *Cost:* medium. Sweeps need a cap, because the browser host evaluates on the UI thread.

### Next, mostly content (low cost)

**6. Formula Gallery and Hall of Shame.**
- 40 to 60 plates of celebrated formulas, each with a placard, Run it and Break it: the LAMBDA factorial, a one-formula calendar, Roman numerals, Collatz, Game of Life, and three formula-art pieces (Sierpinski, Mandelbrot through the IM* functions, braille plots).
- The Hall of Shame shows the 1900 leap day and `0.1+0.2`.
- It doubles as an end-to-end regression suite. The recursive plates wait for the depth fix.

**7. Paste and detach.**
- Pasting `=XLOOKUP(F2,$A$2:$A$99,$D$2:$D$99)` turns its references into named local test inputs in one honest click. ROW and OFFSET are still refused.
- This removes the Explorer's biggest adoption cliff without faking a grid. The critique found it missing from the shortlist.

**8. Boundary torture matrix.**
- One click fires Excel's treacherous inputs at any formula or add-in function, laid out as a Tufte matrix: blank, `""`, `"12"`, TRUE, 0, -0, 1e308, 60, #N/A, `{1,2;3,4}`, and UTF-16 surrogates.
- It sits next to the witness-bank provenance. On the Windows desktop it adds a one-click live diff against the local Excel.

**9. LAMBDA Dojo.**
- Graded challenges with hidden tests, building up to MAP, REDUCE, SCAN and recursion.
- The test-suite runner already exists, so the main cost is writing the suites. The recursive tiers wait for the depth fix.

**10. Daily "What does Excel say?" and Formula Golf.**
- A daily puzzle reusing the existing quiz. Golf asks for the shortest formula that produces a target spill, judged as described above.

**11. Share card.**
- One click produces a typeset image or link of the formula, the result and the ribbon. FormulaLink already exists.
- The "Reveal" animation is optional, skippable, honours reduced motion, and shows only the real single-pass order.

### Folded in or later

- **Spill shape theatre:** input and output shapes side by side, with broadcasting shown. SCAN strips are allowed; REDUCE internals are not. It needs operand shapes from the trace in item 4.
- **Dates ruler:** folds into the format lab and the environment bar.
- **Error Zoo:** folds into the Hall of Shame and the Error Flow.

### Cut

- **Formula Radio.** It invents an audio mapping Excel knows nothing about and tests nothing.
- **Kids' Number Machine.** It is for another audience, the cost is very high, and it does not fit LET, LAMBDA or add-ins.
- **Function vocabulary cards.** They duplicate the Handbook and the Function Bank, and many functions just refuse in a values-only host.
- **Two skins, Tufte versus maximal, as a feature.** The critique calls a maximal skin a gimmick that undercuts trust in the tool. Maximal energy belongs on the share card and the gallery, not in the working tool.

## What the critique adds to the to-do list regardless of picks

- **LAMBDA recursion depth:** match Excel's limit. Today the cap is 64.
- **`Trial` settings:** add `date_1904` and the legacy formula form.
- **Parts view:** retire the re-evaluating parts view, or label it as an approximation, until the single-pass trace exists.

## Picks to build first (proposal)

1. **Format and Conditional Formatting Lab.** Most of the engine work already exists. It is the cleanest presentation test.
2. **Number Microscope**, with Compare. Tiny cost, and it is the bit-exact story in one glance.
3. **Add-in Cabinet and Stage.** The owner's add-in integration test, and our differentiator.
4. **Evaluation Ribbon with Error Flow**, starting with the calc-fml single-pass trace. It is the signature view, and the trace fixes an honesty gap.
5. **Paste and detach.** Small, and it makes the Explorer useful for formulas copied from real workbooks.

The owner decides which ideas become beads.
