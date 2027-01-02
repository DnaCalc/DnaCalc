# Compatibility policy

Started at the owner's request on 1 January 2027. This page says where DNA Calc is not as Excel, why, and what a person or an
agent can do about it. It has functions and fonts now. Documents, VBA and security get their sections later
([what comes later](#what-comes-later)).

For the people who use DNA Calc: [`docs/user/compatibility.md`](../user/compatibility.md). A change here that they can notice is
made there too.

## The rules

1. **Excel for Windows is the measure, on every platform.** A platform may refuse something it hasn't got. It never answers
   differently ([the Mac policy](MACOS_POLICY.md)).
2. **We refuse, we don't guess.** What we can't do as Excel does gives a typed refusal that says what is missing. It never looks
   like an ordinary result.
3. **Every gap is one of four kinds,** and its place says which:

   | Kind | What it means | Where it is listed |
   |---|---|---|
   | A fault | We mean to be as Excel and are not yet | a bead, and for results [`difference-causes.json`](../maintenance/RESULTS.md) |
   | Not done | We know that it is missing and have put it off | this page |
   | A decision | We are different on purpose, and stay so | this page, or [the rules for the UI](front-end/UI_RULES.md) |
   | A lever | It depends on the computer or on what the person wants, and they can choose | this page, with [the card](#the-card) where a control shows the gap, and always in [the one place for settings](#the-one-place-for-settings) |

4. **A lever never changes the workbook.** It belongs to the person and the computer. A file doesn't set it or ask for it, as with
   [Windows compatibility for add-ins and macros](../architecture/WINDOWS_COMPATIBILITY.md).
5. **The default is the nearest to Excel** that this computer can do lawfully without being asked anything.
6. **We hand on nothing that isn't ours to give.** Where Excel has a part that only Microsoft may distribute, we use the one that is
   on the computer, link to Microsoft's own download, or bring an open one that does the same work.
7. **An agent has every lever that a person has,** as a command with the same effect.

## Functions

The engine gives Excel's results to the last bit, and no more than Excel has. These are the exceptions.

### Not done

Entering one of these gives a refusal. `cargo test -p calc-func --test integration compatibility_policy` compares this list with the code.

| Function | Why |
|---|---|
| COPILOT | Microsoft's own service answers it, for an account with Microsoft |
| DETECTLANGUAGE | as COPILOT |
| TRANSLATE | as COPILOT |
| STOCKHISTORY | as COPILOT |
| PY | Excel runs the Python on Microsoft's computers |
| HAS, HASANY, HASALL, FLATTEN | They belong to lists in cells, which only a test version of Excel has |
| CALL, REGISTER.ID | Excel allows them on a macro sheet only, and so refuses them in a cell as we do. Macro sheets are not calculated yet |

WEBSERVICE and IMAGE fetch from the network, and macro security has a say in that. Functions of add-ins are as the add-in makes them.

### Decisions

| What | Decision |
|---|---|
| The last bit on Intel and AMD | Both are right: Excel's own results differ. The person chooses, and this computer's processor is the default ([x87](x87-in-calc-func.md)) |
| Changes from one version of Excel to the next | The newest version we know is the default, and older ones from 2606 on can be chosen ([versions](excel-versions.md)) |
| Excel for Mac | Its last digits are its own. We give those of Excel for Windows, on a Mac too |
| Formulas that hang or crash Excel | We give the result, or a refusal. We don't copy the failure |
| An answer that depends on chance, or on what Excel calculated before | We keep one steady answer, or decline (owner, 1 January 2027). No workbook can rely on Excel's. Each kind, with the version of Excel, an example and both answers, is on the page for users, [steady answers](../user/steady-answers.md); the test workbooks are in [`known-differences.tsv`](../../crates/calc-host/tests/fixtures/engine/known-differences.tsv). A new kind goes into both |
| An answer that depends on one computer | We decline: the short month name in a few calendars that a number in the format chooses |
| Apply Names where a LET or LAMBDA name has the same spelling | The reference stays as it is. Excel writes the name there too, which changes the result without a message ([set 32](../reviews/codex-answers.md)) |
| The file's name in results that Save As saves | The new name. Excel saves the old one in `CELL("filename")` and FORMULATEXT until something is calculated, and shows the new one once the file is opened ([set 35](../reviews/codex-answers.md)) |
| A name of the workbook where a tab has the file's own name and a name of its own with that spelling | The formula bar and macros show `=[0]!Robins`. Excel shows `=Birds.xlsx!Robins` for both, and Enter without typing then changes the result without a message ([set 33](../reviews/codex-answers.md)). FORMULATEXT gives Excel's text, as it is a result |
| RANDARRAY with a bound that is an overflow | We decline. Excel's numbers lie outside the bounds |
| Near ties in FORECAST.ETS and its seasons | Left as they are, where the choice hangs on the last digits of the history |

Each with its evidence and number of cases is in [`difference-causes.json`](../../crates/calc-func/difference-causes.json), decisions
`varies` and `documented`. That file leads, and this table says it in short.

### Regions

The region decides how dates, numbers and some texts are read and written. It comes from the computer or the person, as in Excel.

| Region | State |
|---|---|
| The regions of Europe and the Americas that we measured, India (English) | Excel's answers, with its oddities. `TEXT(1.5,"0.00")` is `#VALUE!` in Hungary, Poland and Czechia, because the point stands between the parts of a date there |
| Japan | LENB, LEFTB, RIGHTB, MIDB, FINDB, SEARCHB, REPLACEB, ASC, DBCS and PHONETIC decline for anything but plain ASCII text: how they count depends on the code page of the computer, which we have not measured. Years of an era are written as Japanese users have them, not as an English Office in Japan does |
| Turkey | A fault, not a decision: ı and i are not yet two letters in UPPER, LOWER, PROPER, SEARCH and sorting |
| Thailand, Vietnam | No data yet |

A region we have not measured takes the general rules. We don't claim that it is right.

## Fonts

This is the worked example of a lever.

**The gap.** New workbooks use Aptos Narrow. Only Office has it, and Microsoft's licence lets nobody hand it on or host it. Office
downloads it for itself and doesn't install it in Windows, so that Windows tells other programs nothing and gives them Arial. Arial
is 12% wider, and texts and numbers no longer fit where they do in Excel.

**What DNA Calc takes,** the first that there is:

1. Aptos, where it is installed.
2. The files that Office downloaded for itself, on Windows. The program reads them for its own windows and prints with them. It
   gives them to no other computer, and a web page can't read them. On a Mac they lie inside Office, where we don't look.
3. Morrow Sans, which comes with DNA Calc: an open font, as wide as Aptos (99.8% over Excel's own widths at the default size). On the sheet
   its digits and letters take the whole pixels that they take in Excel, so columns fill and overflow alike.

**The levers.** The person can install Aptos from Microsoft's own page, on Windows or a Mac. The person can also have Morrow Sans always,
to see the same on every computer. Both only change what is seen: the workbook keeps the name of its font.

**Other fonts.** Calibri is drawn in Carlito where it is missing, which is as wide. Any other missing font is drawn in the nearest that
the computer has, and the card says so.

| Lever | Person | Agent |
|---|---|---|
| Aptos, or always Morrow Sans | the card; **File**, **Options**, **Compatibility…** | `compatibility.aptos` with `"aptos"` or `"morrow"` |
| Show the card or not | the same two places | `compatibility.font-card` with `true` or `false` |

PDF files that a macro or `dnacalc print` writes take the first of the three that there is, whatever the person chose for the screen.

## The one place for settings

**File**, **Options**, **Compatibility…** shows and controls every lever (`apps/dna-kit/src/dialogs/compatibility.rs`). The owner asked for
one central place on 1 January 2027. A card changes the same settings and leads there; no other dialog holds one of its own.

| Tab | Lever | Agent |
|---|---|---|
| Fonts | Aptos, or always Morrow Sans | `compatibility.aptos` |
| Fonts | The card for a missing font | `compatibility.font-card` |
| Calculation | The processor whose last digits we give: this computer's, AMD's or Intel's | `compatibility.processor` with `"this"`, `"amd"` or `"intel"` |
| Calculation | The version of Excel we answer as | `compatibility.excel-version` with a number such as `2609` |

Not there, and why:

- **The region** is the computer's own, as for Excel. Only a start from the command line names another (`--locale`).
- **Windows compatibility for add-ins and macros** is chosen when the program starts ([its page](../architecture/WINDOWS_COMPATIBILITY.md)). It
  belongs here once it can change while the program runs.
- **Macro security** is about trust, and its choices belong to a workbook. It comes with the section on security.
- **Excel's own options,** such as AutoCorrect, are no compatibility settings: Excel has them too.

## The card

A small amber (i) on the corner of a control marks that DNA Calc is not as Excel there, and that the person can do something about it. It
opens a card. There is this one card for all such gaps (`apps/dna-kit/src/notice.rs`).

- It stands at the control that the gap concerns, and only while it concerns what is selected. The font box has it while the active
  cell's font is not the one you see.
- The pointer on the mark opens the card. So does the keyboard in that control; F1 then goes into the card and Escape leaves it.
- The card says what is missing, what you see in its place and what stays the same. Below that are the choice, a link to what can
  be got elsewhere, *More about compatibility*, *All settings…*, *Dismiss*, and *Don't show this card again*.
- *Dismiss* closes the card, and the mark stays as long as the gap does. *Don't show this card again* takes this kind of card away for
  good, until **File**, **Options**, **Compatibility…** brings it back.
- It never interrupts. What stops the work, such as macros that are switched off, has its own message.

The same card says one thing that is not about Excel: at the end of the status bar it shows that DNA Calc keeps the person's last steps
for a report, because they asked for it (`apps/dna-kit/src/steps.rs`). It can't be hidden while that is on; it shows the steps,
forgets them and ends it.

To add one: write the gap into this page first, with its levers. Then give `notice::card` a `Gap`, add the choice to the Compatibility
dialog, and add a command for each lever.

## What comes later

- **Documents:** what of a workbook file is kept, shown or refused.
- **VBA and add-ins:** what is missing of Excel's object model and of Windows. [Windows compatibility](../architecture/WINDOWS_COMPATIBILITY.md)
  is a lever of this kind already and may get the same card.
- **Security:** where our levels differ from Excel's ([macro security](macro-security-modes.md)).
