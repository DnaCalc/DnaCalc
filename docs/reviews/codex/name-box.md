# Entering an existing name in the Name Box changes another sheet

**On Sheet1, `=Aether` reads A2. Typing `Aether` in the Name Box creates a workbook name for A1 instead of selecting A2.** A formula on Sheet2 changes from 0 to 11 without a cell edit. Undo restores 0. Redo, save, reopen and full calculation leave 11.

## The only difference is how you type Æ

1. Enter 11 in Sheet1!A1 and 29 in A2. Define `Æther` for **Sheet1 only**, referring to `=Sheet1!$A$2`. There is no workbook name.
2. In Sheet1!B1 enter `=Aether`. It shows 29. Insert Sheet2 with Shift+F11. In Sheet2!A1 enter `=IFERROR(Aether,0)`. It shows 0 because Sheet1's local name is unavailable there.
3. Return to Sheet1, select A1 and type `Aether` in the Name Box. Press Enter. Compare with typing `Æther` in a fresh copy.

| Name Box entry | Selection | New workbook name | Sheet1!B1 | Sheet2!A1 after reopening |
|---|---|---|---:|---:|
| `Æther` | A2 | None | 29 | 0 |
| `Aether` | A1 | `Aether` refers to `=Sheet1!$A$1` | 29 | **11** |

The original local name still refers to A2. In a separate one-sheet example I entered 7 after the jump. With the stored spelling A2 changed and `=10*A1+Aether` gave 117. With the other spelling A1 changed and the same formula gave **99**. Both numbers survived reopening. Typing the stored spelling avoids the extra definition.

## The Name Box treats a failed lookup as a request to edit

The [Name Box contract](../../../apps/dna-kit/src/dialogs/define_name.rs#L144-L161) says to go to an existing name and define a new one only for text that is neither an address nor a name. There is exactly one name here. [Formula lookup](../../../crates/calc-engine/src/read.rs#L591-L610) uses the [defined-name key](../../../crates/calc-value/src/id.rs#L248-L256). It treats `Æ` as `ae`, `Œ` as `oe` and `Ĳ` as `ij` [in either case](../../../crates/calc-value/src/name_case.rs#L70-L96).

[Enter](../../../apps/dna-shell/src/workbook/bridge.rs#L70-L80) asks the [address parser](../../../crates/calc-skin-host/src/query.rs#L2494-L2498). It uses the [general workbook comparison](../../../crates/calc-session-types/src/source_address.rs#L104-L106) for [defined names too](../../../crates/calc-session-types/src/source_address.rs#L186-L201). That misses these three pairs. [Go To](../../../apps/dna-kit/src/dialogs/go_to.rs#L65-L71) refuses `Aether` without changing anything. The [Name Box fallback](../../../apps/dna-kit/src/dialogs/define_name.rs#L161-L182) checks only ASCII case and then defines the text for the selection. The [host's duplicate check](../../../crates/calc-host/src/names.rs#L290-L296) checks the workbook scope, where nothing yet has that name.

Use the defined-name comparison when resolving names and checking whether the text is already taken. Keep the separate sheet and table rules and the [deliberate refusal of ambiguous addresses](../../../crates/calc-skin/tests/contract.rs#L87-L99). With `CountBirds` already in both scopes, I got that refusal. This case needs no ambiguity, [Copy Sheet](copied-local-name.md), [Apply Names](applied-name.md) or [F3](pasted-name.md).

In 64 further trials I reversed the spelling and varied the scope. All six switches between the three pairs above created a workbook name when only a local name existed. Starting with just the workbook name gave six refusals, “That name already exists in this scope”. All 32 exact spellings and 16 switches involving `Straße`, `ÉTÉ`, `NESTS` or `ﬁnch` went to A2. Four genuinely new names were correctly created. I checked both formulas and all 74 definitions in the 64 files. [Excel's Name Box](../codex-answers.md#L127-L133) finds `Æther` when given `Aether`, as the repaired command does.

## A zero hides the new reference

The [TLA+ model](cases/NameBox.tla) asks whether visiting names that a formula already recognizes can create a definition. `L` types the stored spelling, `B` types the other spelling, `G` tries the other spelling with F5 and `S` selects A3. A1, A2 and A3 hold 11, 29 and 0. Each command finishes before the next starts. The model takes the spelling comparison as an input. It does not implement Unicode rules or model the timing of replies.

The shortest counterexample is **`B`**. Selection stays at row 1 and the workbook name changes from absent to row 1. That breaks `NoEdit`, which requires `global = 0`.

| TLC state | `history` | `selected` | `global` | Sheet2 in Classic |
|---|---|---:|---:|---:|
| Initial | `<<>>` | 1 | 0 | 0 |
| Type `Aether` | `<<"B">>` | 1 | 1 | **11** |

TLC checked progress in 341 states. Using the same key for both spellings also kept the workbook unchanged in all 341 states. This changes only the model.

I replayed every four-command history in Classic, with a formula for each spelling on each sheet. In **175 of 256** runs with `Æther` and `Aether` the box added a name. It referred to A1 in 85, A2 in 45 and A3 in 45. The 130 definitions for A1 or A2 changed both Sheet2 formulas immediately. The other 45 still showed 0. Changing A3 to 47 made both show 47. None of the 256 matching controls with `Straße` and `STRASSE` added a name.

All 2,048 selections and 19,832 calculated readings agreed with the model's destinations and the source cells. I reopened before the commands in half the trials, undid and redid each unexpected definition, then changed A3, undid, redid, saved, reopened and recalculated. Across 1,024 files saved before and after the A3 edit, I checked 1,374 definitions, 3,072 inputs and 4,096 formulas and results in the XML.

## Run the case

The [native Classic case](cases/name-box.sh) passed the stored spelling and failed only the last comparison with `Aether` on two clean isolated builds: `fc47beb6d4aba291f16d9c6b1830bf89168d6e58` and `39a2e473e521b4f8fca9f31f9356a421eaeb36a9`. The longer trials ran on the first build, where the existing Name Box and Go To tests passed. Linux, Rust 1.94.1, Bash and jq. The test calls the page's Enter handler and workbook service, without physical keys, a browser or live Excel.

```sh
bash docs/reviews/codex/cases/name-box.sh target/name-box-review
```

With TLC 2.19 on the path, run these commands from the repository root. The first TLC run should report `Invariant NoEdit is violated`. The second checks progress and writes all histories. The third checks both properties with the same key.

```sh
mkdir -p target/name-box-model
cp docs/reviews/codex/cases/NameBox.{cfg,tla} target/name-box-model/
cd target/name-box-model
tlc -workers 1 NameBox
sed '/^INVARIANT/d' NameBox.cfg > BoxPaths.cfg
tlc -workers 1 -config BoxPaths.cfg -dump boxpaths NameBox
sed 's/SameKey = FALSE/SameKey = TRUE/' NameBox.cfg > BoxKey.cfg
tlc -workers 1 -config BoxKey.cfg NameBox
```
