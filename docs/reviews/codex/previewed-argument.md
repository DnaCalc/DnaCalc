# Function Arguments can save a reference as text

**Repaired January 2.** The [first change](https://github.com/DnaCalc/DnaCalc/commit/b8e43959d2b44070d57189fbcd13fd0b304af484) kept `A1-1` and `Birds` intact. The [second](https://github.com/DnaCalc/DnaCalc/commit/252a3e103807b6b8b2d397467149f9c188ca8bcc) covered alternate spellings. On `994d53f85` all 48 trials matched direct entry, including the 96 saved counts. [Independent replay](STATE.md#resume-here).

## The dialog quotes STRASSE

1. Enter `=MissingBird` in A1 with no such name. Define the workbook name `Straße` as `=Sheet1!$A$1`. Enter `=COUNT(0)` in B1 and `=COUNT(STRASSE)` in C1.
2. Select B1, press Shift+F3 and replace 0 with `STRASSE`. Allow the preview to show `#NAME?` before accepting. Both cells show 0, but B1 now contains `=COUNT("STRASSE")`.
3. Change A1 to 29. B1 stays at **0**. C1 gives **1**. Save, reopen and recalculate. The difference survives. The saved name still refers to A1. Accepting before the preview, or using `Straße` even with the preview, gives 1 in both cells.

The dialog [lists the names](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L99-L106) and [checks the typed word](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L351-L356) by converting both to lowercase. `straße` and `strasse` remain different. The workbook's [defined-name rule](../../../crates/calc-value/src/name_case.rs#L77-L96) treats them as the same name. A preview showing `#NAME?` can therefore make the dialog quote a valid reference. [Local names in F9](selected-name.md#f9-reads-47-instead-of-the-local-11) use a different comparison.

On clean `9433c0ba3966aa971663586f50a6db04da8a8f2a`, 12 name pairs, two spellings and two preview timings gave **five wrong counts in 48 trials**. Only the alternate spelling after a preview failed: `Straße` / `STRASSE`, `Größe` / `GRÖSSE`, `Æther` / `AETHER`, `Œuvre` / `OEUVRE` and `Μέγεθος` / `μέγεθοσ`. I checked the name, formula and result in all 48 files. The [native case](cases/empty-argument.sh#L84-L171) below includes the first pair. The test controls when the answer arrives. It does not measure browser timing or Excel behavior.

The `STRASSE` case repeated on clean `c8f390707a9b397b7e15bc3cc0ab044baae3b041`. That commit records [DNA Calc's rule](excel-questions/previewed-argument.md): the dialog must preserve a reference to a known name in every function. All 310 COUNT and 80 N trials from the original report now agree with direct entry.

## Before the January 2 repair

**The same two entries can leave a count of 2, 1 or 0.** While A1 shows `#NAME?`, the preview in Function Arguments can change `A1-1` into `"A1-1"`. After A1 is corrected, the quoted text never reads A1 again. Entering the complete formula directly keeps both references.

## The error hides the change

1. In a blank workbook enter `=MissingBird` in A1, with no name of that spelling. Put `=COUNT(0,0)` in B1 and `=COUNT(A1-1,A1-2)` in C1.
2. Select B1, open Function Arguments with Shift+F3 and replace the two zeros with `A1-1` and `A1-2`. Accept before or after the workbook has answered as below. Both B1 and C1 now show 0. Undo restores the original two zeros in the formula. Redo brings back the change.
3. Replace A1 with 29. Save, reopen and calculate the workbook. The direct formula in C1 counts **28 and 27**, so it shows **2** in all three runs.

| Previews delivered before OK | Saved B1 formula | B1 after correcting A1 |
|---|---|---:|
| None | `=COUNT(A1-1,A1-2)` | 2 |
| First box only | `=COUNT("A1-1",A1-2)` | **1** |
| Both boxes | `=COUNT("A1-1","A1-2")` | **0** |

One box suffices: `=COUNT(A1-1)` gives 1 and `=COUNT("A1-1")` gives 0. A defined name fails too. Define `Birds` as `=Sheet1!$A$1` before opening the dialog. Entering `Birds` and `A1` can save `=COUNT("Birds",A1)`, giving 1 even though both arguments should read the same number. In the saved workbook the definition still points at A1.

## A correct preview can lead to the wrong formula

The [recent repair](https://github.com/DnaCalc/DnaCalc/commit/8be2aa89ca5a73ab94c70ed30a6929ae669bb22f) clears the [answer for a previous spelling](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L114-L119) and protects a single cell address. Here the workbook answered for the **current** spelling. The [preview](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L451-L486) reports the same error for an unknown word, a known name pointing at an error and a subtraction involving that error.

[The dialog decides what needs quotes](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L318-L333) using the displayed error and a set of characters that includes minus but excludes plus. Neither `Birds` nor `A1-1` is a single cell address. Both pass the word test. The decision affects both [leaving a box](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L423-L436) and [OK](../../../apps/dna-kit/src/dialogs/function_arguments.rs#L366-L379). The sum with `+` stayed a formula in every control. The workbook calculated exactly the formula it received.

## Check what waiting changes

The [TLA+ model](cases/Preview.tla) considers one to five boxes. After each edit either all previews so far arrive or the next action happens first. It models the quote decision for these subtractions only. It does not model partial replies or measure elapsed time. The shortest counterexample is one box, wait for the answer, accept. The resulting count is zero instead of one. Progress passed in 181 distinct states. Protecting expressions in the model kept the count correct in every state.

The native dialog matched all 62 complete timing patterns. With `=MissingBird` in A1, **57 of 62** saved a low count after correction. Entering `#NAME?` itself gave the same 57 differences. The 186 controls used addition, a division error or an initial number. All agreed with direct entry. The two sets of 57 undercounted by 402 in total. These are enumerated schedules, not a frequency estimate for people typing.

In 80 further `N` trials, ten saved 0 instead of the corrected number. Both ways of supplying `#NAME?` affected `Birds`, `-A1`, `A1-1`, `Birds-1` and `A1-A2` after preview. `A1`, `$A$1`, `(Birds)`, `A1+1` and `Birds+1` agreed. I checked the formulas and values in all 390 XLSX files, including the name definitions in the 80 `N` trials.

## Reproduce on Linux

The [case](cases/empty-argument.sh#L72-L164) failed only its final comparison on a clean isolated build of `f46b6d4273cb47adf9cd1cab8f04f483250825a2`. It drives Classic's native page, Shift+F3, the workbook query, OK, Undo, Redo, save, reopen and recalculation. The native page has no browser timer. The test delivers the workbook's reply through the dialog's note formatter and sets the value field at a chosen boundary. It checks calculated values, not just saved values. I did not test physical typing, browser timing or [Excel for Windows](excel-questions/previewed-argument.md).

```bash
bash docs/reviews/codex/cases/empty-argument.sh target/argument-test previewed_argument
```

With Java 21 and TLC 2.19, the first run should report `Invariant Independent is violated`. The other two check progress alone and the alternative rule.

```bash
mkdir -p target/argument-model
cp docs/reviews/codex/cases/Preview.{tla,cfg} target/argument-model/
cd target/argument-model
jar=${TLA2TOOLS_JAR:-/usr/local/share/tla2tools.jar}
java -cp "$jar" tlc2.TLC -workers 1 Preview.tla
sed '/^INVARIANT/d' Preview.cfg > Progress.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Progress.cfg -dump histories Preview.tla
sed 's/ProtectExpressions = FALSE/ProtectExpressions = TRUE/' Preview.cfg > Guard.cfg
java -cp "$jar" tlc2.TLC -workers 1 -config Guard.cfg Preview.tla
```
