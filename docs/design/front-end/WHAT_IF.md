# The What-if view

What-if shows many states of one workbook at once: the workbook as it stands, its cases, and where each result goes as each input moves.
The Grid is about place, the Notebook about reading order, the Model map about what feeds what, the Board about things and their states. All of
these show one state. This one shows the difference between states.

Asked for by Govert on 28 December 2026: "Consider economic, financial, engineering and other domains, and the way people use Excel in such
various areas", and after the first design: "what would Tufte do here? [...] Let's make the What-if a visually rich view, like the Model map is
graphically rich." The longer study with a worked example is [a separate document](https://claude.ai/artifact/1LiD15VheYxN7N965ypW7k); this file
keeps what the product needs of it.

Built so far: sections 3 to 7, in `apps/dna-view-whatif`. Designed and not built: section 8 and what section 7 leaves for later.

## 1. One frame for every field

RAND's researchers sort a question about the future into four groups, XLRM ([Lempert, Popper, Bankes](#sources)). It fits a spreadsheet:

| XLRM | In the view | In a workbook |
|---|---|---|
| Levers | your choices | input cells that you decide: price, plant size |
| Exogenous uncertainties | uncertain | input cells that the world decides: demand, cost |
| Measures | results | formulas that you judge by |
| Relationships | the model | all other formulas |

You may choose the best price. You may not choose the best demand. Excel's dialogs call both "changing cells", which invites the mistake.
The view calls both *inputs*. One that the world decides gets a range (section 7), and a case that sets it decides it.

Five questions follow, whatever the field:

| Question | Theory | What people use today |
|---|---|---|
| What if we do this? | scenario analysis | case columns with a selector cell, Scenario Manager |
| What matters? | sensitivity analysis | two-input data tables, tornado add-ins |
| What does it take? | break-even, switching values, goal seeking | Goal Seek, once for each input |
| How sure? | propagation of distributions by repeated runs (Monte Carlo) | @RISK, Crystal Ball, RAND in a data table |
| What is best? | optimization | Solver |

They are one act: some inputs get other values, and some results are read. That is a data table with any number of inputs, and it is the only
thing the view asks of the engine (section 6). And they are one chain. A person finds a good answer, tests how fragile it is, and looks again.
Hence one model beneath, and two ways to look at it: a table that is laid out by the five questions, and a picture (section 3).

### Warnings from the literature that shape the view

1. **One input at a time isn't enough.** Of 280 papers with a sensitivity or uncertainty analysis, 42% moved one input at a time, which leaves
   nearly all combinations unexplored ([Saltelli and others](#sources)). So every curve is drawn at the case that is shown now and follows when
   another input is dragged, two inputs have a map, and an input that does nothing at this state stays findable.
2. **The forecast isn't the average.** A model with limits or curves gives another average than the result of average inputs. This is why
   section 7 exists.
3. **The winner disappoints.** The best of many uncertain options does worse than promised, on average (Smith and Winkler's optimizer's curse).
   A best answer is to be checked with fresh runs.
4. **Best may be fragile.** Robust optimization, conditional value at risk and robust decision making are three answers to that.

## 2. What would Tufte do?

The first sketch had a table, a tornado, a two-input table and a dot plot, side by side. Tufte's advice points elsewhere. The principles
are from *The Visual Display of Quantitative Information* and *Envisioning Information*; the choices are ours.

| Principle | What it became here |
|---|---|
| Show comparisons; compared with what? | One horizontal scale for a result runs down the whole page. Every case and every input is read against the same two vertical lines, *Now* and the target. |
| Small multiples | Inputs are rows and results are columns, and each field is the same small picture. |
| Data-ink; erase what tells nothing | No boxes, no grid lines, no legend. The axis is a *range frame*: a line only from the lowest to the highest value reached, with those two numbers. |
| Integrate words, numbers and pictures | A curve's ends carry the input's own values, a case's mark carries its number, and a crossing carries the value at which it happens. |
| Micro and macro readings | From afar, the widths say what matters. Near by, every point of a curve is a state of the workbook that can be visited. |
| Show the data | An error is a gap with the error's text, and not a line drawn across it. |

### The curve is the bar

A tornado puts the inputs in rows and draws a bar from the result at the low end to the result at the high end. It loses the way between. A
spider plot keeps the way and lays all inputs over each other, which few can untangle beyond five. Eschenbach's comparison says that a report
often needs both ([1992](#sources)).

We let the bar *be* the curve. In each row the horizontal direction is the result, on the shared scale, and the vertical direction is the input,
low at the bottom and high at the top. The space between the curve and the
state that is shown now is filled, in one colour where the result goes up and in another where it goes down. From afar the filled widths make the
tornado, sorted. The colours don't say good or bad: the view can't know whether more is better. Near by:

- a straight slant is a proportional answer,
- a bend is a limit: here demand passes what the plant can make,
- a curve that turns back has a best value inside the range, and a tornado would have drawn a short bar and called it unimportant,
- a vertical line means that this input does nothing here,
- where the curve crosses the target stands the value that gets there. Appraisers call it a switching value. It is Goal Seek for every input at
  once, and it is there without asking.

JMP's Prediction Profiler is the nearest relative: a trace for each factor, and lines to drag. It lays the traces side by side over the input. We
lay the result along the shared direction, because that is what is compared.

## 3. The table and the picture

After the first version Govert wrote: "I think these might be two what-if views, not one - the table view and the graphical view, and a big
screen might show them side-by-side and a small screen as alternates." A table answers in exact numbers and in words, a picture in shapes. So
there are two blocks, `what-if-table` and `what-if-picture`, over one state: a value typed in one moves the mark in the other. The menu
has one view, *What-if*. It shows both from a width of about 1,100 pixels, and otherwise one of them with a switch. Either block can stand in
a view that a person makes.

### The table

| Question | What stands there |
|---|---|
| What if we do this? | the inputs and results as rows, *Now*, each case and *You try* as columns. Values of a case can be typed over |
| What matters? | the inputs from the widest effect down, with where each result goes |
| What does it take? | a target for each result, and the value of each input that alone reaches it. A press tries it |
| How sure? | between which values each result lies 8 times in 10, for each case, and the inputs that are not sure |
| What is best? | greyed out until there is a Solver |

A row of the five questions stands above the table and the picture, in both widths. Govert asked for it on 29 December, "so that scrolling is
not the only discovery mechanism", with *What is best?* on it, "even if grey for now": before, that question stood grey at the very end of the
table. A press, or 1 to 4 on the keyboard, goes to the answer. The row marks the question that a person has scrolled to: in the table where
it is shown, otherwise in the picture. Its tip is the answer in a sentence. The row replaced two buttons, *Solver…* and *How sure?*; the
picture has a part *How sure?* from the start, which offers the ranges.

Under each question stands its answer in a sentence, made of texts that cells show: "Price matters most: between 36.00 and 44.00 it moves Net
present value from 79,404 to 162,348." Choosing a question brings the part of the picture that answers it into sight and quiets the rest, until the person scrolls on or presses Escape.

### The picture

| Part | What stands there |
|---|---|
| Head of a result | its name, its value in this case as a large number, what that is now, and a field for a target |
| Cases | a row for the worksheet as it stands (*Now*), each scenario of the workbook, and *You try*. A mark on the scale, a line from Now to it, and the inputs that the case changes, in words |
| Inputs | a row each, with its value, a slider, the low and high end that may be typed over, and a curve for each result |
| Two inputs | a map: colour and contour lines of one result over both inputs, the line of the target, and a cross that is dragged |

Nothing has to be set up. The engine names the numbers that formulas read and the formulas that nothing else reads, with labels from the sheet
beside or above them. The view moves up to 40 inputs a little, takes the three results that most of them move, and shows the eight inputs that
matter most. *Results* and *Inputs* choose others, *Show all* shows every one.

Without ranges an input goes a tenth to either side, and a whole number goes in whole steps. The view says so. A range typed for an input is
kept for it. A number that its cell shows with decimals, such as 22.00, doesn't go in whole steps. A target between two whole steps is told as
"373 to 374".

Dragging a curve, a slider or the cross makes *You try*. All other curves follow, because they are now drawn at that state. *Keep* saves it as
an Excel scenario, *Enter in cells* puts its values in the worksheet as one step of Undo, Esc lets it go. The row for it is there before anything is tried, so that nothing moves under the hand that drags. **Until Enter, no cell changes.**

An empty workbook, or one without a number that a formula reads, offers three ready models from three fields: a new product, a house loan, a
steel beam.

Solver stands in the bar, greyed out, until it is built. It is separate work.

## 4. Where things are kept

| What | Where | Without it |
|---|---|---|
| Cases | Excel scenarios. Excel gives a scenario one worksheet and 32 cells, so a case over two sheets is two scenarios of one name, and the view joins them | Excel shows and changes them |
| Results and inputs chosen, ranges, targets | the view's document in the workbook, tied to the cells so that they follow inserted rows | the view chooses again |
| How sure an input is | the table *Uncertainty*, on a worksheet of its own | the table is ordinary cells in Excel; without it every input counts as sure |
| The values being tried, the pair on the map, the question chosen | the window | nothing is lost |

### Several models, and where one begins

Govert, 29 December: "Starting with a workbook and no What-If view set up, we should be able to select the what-if model factors, inputs and
outputs, then we get to explore", and a workbook can have several. So a What-if model is a document with a name, its results, inputs, ranges and
targets. The name at the start of the bar opens the list of them (`dna_kit::kept`, the same for every view).

A workbook without one, and every new model, begins with the page *What do you want to explore?* It has the results and the inputs that DNA Calc
found, with its proposal ticked, so a person who agrees presses **Explore** and nothing else. The inputs stand in the order of their effect on the ticked
results, with a bar for each, and the order follows the ticks. Any other cell can be added. **Results and inputs…** opens the page again, with
what is chosen.

**When it calculates.** Opening the view never calls a VBA or add-in function. The calls begin when the person presses **Explore**, chooses results or inputs, or moves a mark in a
model that was kept, and a note beside the button says that What-if will calculate in the background and which functions it calls. Until then the picture has the values in
the cells, and the inputs stand in the order of how many formulas read them. A workbook without such functions is calculated at once. While a person explores, the note says
which functions are called, and its button suspends them or goes on. Slow functions, and how a function holds back: [the fast-calc spec](../fast-calc/SPEC.md), section 5.5. The status bar says the same, and a click there suspends the calls or goes on.

The scenarios stay outside the model. They belong to the workbook, as in Excel, so two models can look at one scenario and each show other results of it.

## 5. Keys

K keeps what is tried, 0 goes back to the worksheet, A shows every input, Esc takes back the last thing. Arrow keys move a slider.

## 6. What the engine does

The view calculates nothing. The contract has what it asks, since 1.118 or the version given:

| Query or change | Answer |
|---|---|
| `WorkbookQuery::Drivers` | the inputs and results of a sheet or the workbook, with labels |
| `WorkbookQuery::Trials` | a list of states, each some cells with other values, and the results to read: a value and its text for each, or a reason. The workbook stays as it is. VBA and add-in functions are called only with `calls` (1.120) |
| `WorkbookQuery::FastCalc` (1.120) | whether trials can answer for some inputs and results, and if not, which cell stands in the way, with the functions that a trial calls |
| `WorkbookQuery::ScenarioCases` | the scenarios with their values |
| `ModelChange::SaveScenarioValues`, `ScenarioChange::Values` | save a case, enter a case |

`Trials` runs on fast-calc (`calc-engine/src/data_table/fast_calc.rs`, [its spec](../fast-calc/SPEC.md)), so its numbers are the bits that an ordinary recalculation
gives. `crates/calc-host/tests/trials.rs` compares the two over the test workbooks. A result behind another data table, in or after a
circular reference, or behind a function that does more than work on its arguments is withheld with that reason and never guessed. The view shows the reason in its place. An answer may hold fewer states than were asked, when its time is over; the
view asks for the rest, and draws what it has.

A curve begins with few points. Where it bends more than a line would, the view asks for points between. What Solver and derivatives need
beneath this is designed in the separate Solver study.

### What it finds in a workbook that nobody prepared

An input is a number that a formula reads, but not one in a list of more than 100. A result is a number that no other number is made from. In a
real model there are hundreds of both, so order matters. The result at the end of the longest calculation comes first: a net present value stands behind many steps, a check or a lookup
behind one or two. A name counts double. Of one formula filled along a row of years only the last cell comes early. The inputs that reach one of
the first twenty results come before the others. The view tries a low and a high value in the first 40 inputs and shows what moves something. It's
still a guess, and a person chooses better under *Results* and *Inputs*. Cells with the same text beside them are told apart by their address.

## 7. How sure: ranges and runs

An input gets a low, a most likely and a high value. 1 time in 10 it is below the low one and 1 time in 10 above the high one, so 8 times in 10
it lies between (decision analysts say P10, P50, P90). Every result then becomes a spread.

- **The set-up is an overlay.** The ranges stand in an ordinary table called Uncertainty, with the columns Input, Now, Low, Most likely and
  High. *Now* is a formula to the input's cell, which is how the table knows the cell and follows it. Inputs stay plain numbers. Take the
  table away and the model is what it was. @RISK writes its functions into the cells instead, and Crystal Ball hides the set-up; we take neither.
- **The picture doesn't change its form.** On the same scale as the curves each case gets a band, 8 times in 10, and the state shown gets fifty
  dots, each equally likely. A study of bus riders found that such dots lead to better decisions than words do. A press on a dot visits
  that run as *You try*, so an odd future can be understood and not only counted.
- **Runs repeat, and all cases get the same luck.** A draw follows from the input's name and the run, so differences between cases come from the
  cases (common random numbers).
- **What a case sets is decided.** An input that a case or a trial gives a value doesn't move there.
- **300 runs a case**, three for each hundredth of every input's spread (Latin hypercube sampling), which is enough for the tenth and the ninetieth
  part. The view counts and puts in order. It gives no average.
- **One name, one luck.** Two rows with the same name move together. Loosely or closely comes later; until then the view says that each
  input moves by itself, because leaving that out makes a spread too narrow without a word.

The values are drawn by the engine, as the value of a formula with the function below, and each run is one state of `Trials`.

### The function for Excel

For the same runs in Excel without DNA Calc there is one function, built into DNA Calc and in a small add-in for Excel
(`crates/calc-uncertain`, `crates/calc-uncertain-addin`):

    =DNACALC.UNCERTAIN("Demand", low, middle, high, run)

It gives this input's value in this run, and the middle value in run 0. The same arguments always give the same answer, so it is not volatile. A
one-input data table over the cell that holds the run is then a complete simulation out of ordinary Excel parts, as SIPmath showed. A list of runs gives a list of values.
The spread is half a normal distribution on each side of the middle, cut off at twice the distance to the low or high value, and it never
crosses zero when the range doesn't. The name
carries `DNACALC.` so that it can't meet a function of Excel or of another add-in, and it is the word of the clock's `DnaCalc.Clock`.

## 8. What is best (not built, separate work)

Solver becomes a sentence under the picture: make this result as large as possible, by changing these, so that these limits hold. Its answer
arrives as a case beside the others, and has curves like any other. The set-up stays where Excel's Solver keeps it. With runs, the aim may be
the average, the bad tenth, or the chance of a target, and the winner is checked with fresh runs because of warning 3.

## 9. Order

1. Cases, curves, targets, the map. Built.
2. The table by the five questions, ranges, runs, the function and its add-in. Built.
3. Faster trials, when the engine keeps a prepared model (the Solver study). The view's question stays the same.
4. Solver, as separate work, then both together.

## Sources

Theory:
- Lempert, Popper, Bankes: [Shaping the Next One Hundred Years](https://www.rand.org/content/dam/rand/pubs/monograph_reports/2007/MR1626.pdf), RAND. XLRM. Later work:
  [robust decision making](https://en.wikipedia.org/wiki/Robust_decision-making).
- Saltelli and others: [Why so many published sensitivity analyses are false](https://arxiv.org/pdf/1711.11359). An overview of
  [the methods](https://en.wikipedia.org/wiki/Sensitivity_analysis).
- Eschenbach: [Spiderplots versus tornado diagrams for sensitivity analysis](https://pubsonline.informs.org/doi/10.1287/inte.22.6.40), Interfaces 22(6), 1992. Abstract read.
- [JCGM 101:2008](https://www.bipm.org/doi/10.59161/JCGM101-2008): propagation of distributions by a Monte Carlo method. Summary read.
- Smith, Winkler: [The optimizer's curse](https://econpapers.repec.org/RePEc:inm:ormnsc:v:52:y:2006:i:3:p:311-322), 2006. Bertsimas, Sim:
  [The price of robustness](https://econpapers.repec.org/RePEc:inm:oropre:v:52:y:2004:i:1:p:35-53), 2004. Abstracts read.
- Rockafellar, Uryasev: [Optimization of conditional value-at-risk](https://sites.math.washington.edu/~rtr/papers/rtr179-CVaR1.pdf).
- Haas: [common random numbers](https://people.cs.umass.edu/~phaas/CS590M/slides/slecture11h.pdf), lecture.
- [Good practice in value-of-information analysis](https://pmc.ncbi.nlm.nih.gov/articles/PMC7373630): the average of a curved model.

Pictures and people:
- Tufte: *The Visual Display of Quantitative Information*, 1983, and *Envisioning Information*, 1990. Not read again for this; the principles as commonly summarized, for example
  in [these course notes](https://websites.umich.edu/~mmmc/516/notes/TuftePrinciples.pdf).
- [What-if analysis for business professionals](https://dspace.mit.edu/entities/publication/21ab7ca9-e3c1-4816-8cbc-65e92f41eb96), CHI 2025, and
  [Praxa](https://arxiv.org/pdf/2510.09791), a grammar from 141 papers.
- [Uncertainty displays and bus decisions](https://mucollective.northwestern.edu/project/uncertainty-bus), CHI 2018.
- Lunzer, Hornbæk: [Subjunctive interfaces](https://www.academia.edu/58588785/Subjunctive_interfaces), 2008. Several scenarios in parallel.

Software:
- Microsoft: [What-If Analysis](https://support.microsoft.com/en-us/office/introduction-to-what-if-analysis-22bffa5f-e891-4acc-bf7a-e4645c446fb4),
  [Solver](https://support.microsoft.com/en-us/office/define-and-solve-a-problem-by-using-solver-5d1a388f-079d-43ac-a7eb-f63e45925040).
- JMP: [Prediction Profiler](https://jmp.com/support/help/en/18.1/jmp/example-of-the-prediction-profiler.shtml).
- [@RISK functions](https://help-risk.lumivero.com/v8/en/@RISK/Function/Function-Reference.htm),
  [Crystal Ball cell types](https://docs.oracle.com/cd/E52437_01/en/crystal_ball_users_guide/ch03s01.html),
  [SIPmath](https://www.probabilitymanagement.org/30-standard), [Analytica](https://docs.analytica.com/index.php/Make_Importance),
  [Vensim](https://www.vensim.com/documentation/sensitivity.html), [EMA Workbench](https://emaworkbench.readthedocs.io/).
