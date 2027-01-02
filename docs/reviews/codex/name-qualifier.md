# Changing a name's capitalization drops the sheet from a formula

**After changing `Robins` to `ROBINS` and back, Sheet2!B1 reads `=Robins` instead of `=Sheet1!Robins`.** Both formulas initially give 11. Define `Robins` on Sheet2 alone and only the edited copy switches to 29. Change the local count to 47, save and reopen, and the two copies give **47 and 11**.

## The same names and inputs give different answers

1. Enter 11 and 29 in Sheet1!A1:A2. Define `Robins` for the workbook as `=Sheet1!$A$1`. In Sheet2!B1 enter `=Sheet1!Robins`. It gives 11.
2. In one copy use Ctrl+F3, select the workbook name, change it to `ROBINS` and save the edit. B1 now reads `=ROBINS`. Change the name back to `Robins` by hand. The sheet reference is still missing. Leave the name alone in the other copy.
3. In both copies define `Robins` for **Sheet2 only** as `=Sheet1!$A$2`. Compare B1, then Undo and Redo this definition. Change Sheet1!A2 to 47. Save, reopen and recalculate.

| Local name created on | Workbook name | Formula on Sheet2 | After definition | After reopening |
|---|---|---|---:|---:|
| Sheet2 | Untouched | `=Sheet1!Robins` | 11 | 11 |
| Sheet2 | Changed and restored | `=Robins` | **29** | **47** |
| Sheet1 | Untouched | `=Sheet1!Robins` | 29 | 47 |
| Sheet1 | Changed and restored | `=Robins` | **11** | **11** |

Undoing the local definition returns 11 in all four runs. Redo restores the split. Creating the local name on Sheet1 instead of Sheet2 reverses which copy follows A2. Re-entering the sheet-qualified formula keeps the intended lookup. No tab was renamed, and the two definitions still refer to the right cells.

## The rename checks only today's result of the lookup

[Name Manager](../../../apps/dna-kit/src/name_manager.rs#L173-L189) sends a rename for a change of case. The [workbook](../../../crates/calc-skin-host/src/names.rs#L244-L248) keeps the existing definition and [asks the engine](../../../crates/calc-host/src/names.rs#L355-L367) to rewrite the uses of that name. For a [workbook name](../../../crates/calc-engine/src/name_change.rs#L435-L472) it replaces the entire occurrence, including `Sheet1!`, with just the new spelling.

[Name lookup](../../../crates/calc-engine/src/read.rs#L591-L619) tries the indicated sheet first and then the workbook. Without a sheet in the formula it tries the formula's own sheet first. With no local name yet, both searches find the same workbook definition. The [check before accepting the edit](../../../crates/calc-engine/src/name_change.rs#L594-L622) compares the identities found and the cell references. It misses the change in which sheet was searched. When Sheet2 already has the local name, the same check refuses to drop `Sheet1!` because the identities would differ immediately.

For a spelling-only rename, keep the explicit sheet on each occurrence. The [recorded Windows Excel answers](../../architecture/ideas/NAME_FACTS.md#answers) confirm the difference between the two lookups. **What Excel writes during the rename is [still a question](excel-questions/name-qualifier.md).** The comparison here is between two DNA Calc workbooks.

## Two actions suffice

The [TLA+ model](cases/NameQualifier.tla) checks whether changing case can make the value differ from the same lookup with `Sheet1!` retained. A command finishes before the next one starts. `R` switches the workbook name's case, `L` creates the local name, `E` changes A2 to 47 and `P` saves and reopens. It models which sheet is searched, not the formula parser or the XLSX writer.

TLC's shortest counterexample uses a local name on **Sheet1** and an initial A2 of 29:

| History | Formula in Classic | B1 | With the sheet retained |
|---|---|---:|---:|
| Start | `=Sheet1!Robins` | 11 | 11 |
| `R` | `=ROBINS` | 11 | 11 |
| `R L` | `=ROBINS` | **11** | **29** |

TLC checked progress in 684 states. Keeping the qualifier in the model also passed `SameResult` in 684 states. I replayed all 60 orders of two case changes, one definition, one edit and one save and reopen, for both local scopes and starting counts of 11 and 29. I also undid and redid each accepted edit and reopened after the last command.

In **160 of 240 histories**, a case change came before the local definition. All 160 finished with the other sheet's lookup. In 30 of those, A2 was still 11 when the local name was created, hiding the mistake until the next edit. In the other 80 histories the local name came first. In 40 it already owned the reference on Sheet1. In 40 it belonged to Sheet2 and Name Manager refused both renames. I counted those 80 refusals separately.

## Run the case

The [workbook case](cases/entry.rs#L4073-L4127) reproduced the split on clean isolated `f7031548632473d32cd1da1a530d0678d52892ef` and `9d5166eb34c5bd74c6062506c0c76545a2e3b74d`. On the latter it also checked both copies after re-entering `=Sheet1!Robins`. Only the last assertion failed: the pairs of results before and after reopening were reversed.

The longer trials used Classic's Ctrl+F3 command and dialog controls on `39a2e473e521b4f8fca9f31f9356a421eaeb36a9` and `f70315486`. All 3,440 calculated readings per build matched the model. I checked 2,160 definitions, 2,880 inputs and 1,440 formulas and results in 1,440 saved files per build. Each file matched its counterpart part for part. These were native Linux tests without physical keys, a browser or live Excel.

Run from the repository root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/entry.sh name_qualifier target/qualifier-review
```

With TLC 2.19 on the path, the first run should report `Invariant SameResult is violated`. The second checks completion and writes the states. The last checks both properties with the qualifier retained.

```sh
mkdir -p target/qualifier-model
cp docs/reviews/codex/cases/NameQualifier.{cfg,tla} target/qualifier-model/
cd target/qualifier-model
tlc -workers 1 NameQualifier
sed '/^INVARIANT/d' NameQualifier.cfg > Paths.cfg
tlc -workers 1 -config Paths.cfg -dump paths NameQualifier
sed 's/KeepSheet = FALSE/KeepSheet = TRUE/' NameQualifier.cfg > Keep.cfg
tlc -workers 1 -config Keep.cfg NameQualifier
```
