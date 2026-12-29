# A button stops calling its macro when its text argument is an exclamation mark

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` both clicks succeeded. The actions retained the workbook and quoted arguments. A1 received `?` and `!` respectively.

## Original failure

A macro creates a Forms button that passes a string to a procedure in the same workbook. Assigning the action succeeds. An exclamation mark inside the string changes the stored action. Clicking the button now reports that a macro in another workbook is unsupported. The local procedure never runs.

Confirmed on master `30e6bf97d41aaa4e0d9420bb22e4377b54a04c7a` with a fresh build. Found while reviewing `fb89c0ded`. The fault also reproduces before the change to the message.

## Reproduce from the repository root

```sh
bash docs/reviews/codex/cases/button.sh
```

The [script](cases/button.sh) uses the project's existing macro test workbook and click driver. Its extra test is built in a temporary directory. It sets `.OnAction = ThisWorkbook.Name & "!'MarkIt ""!""'"` and reads the property straight back. MarkIt writes its argument to A1. The control changes only the punctuation.

| Argument | OnAction read back | A1 after clicking |
|---|---|---|
| `?` | `Events.xlsm!'MarkIt "?"'` | `?` |
| `!` | `Events.xlsm!''MarkIt "'!"'` | empty |

The second click returns `DNA Calc does not model Shape.OnAction in workbook 'Events.xlsm yet (dc-s5kcf)`. The assertion fails.

**Expected** — The action should still refer to Events.xlsm and A1 should contain `!`. With the same punctuation passed directly through the model as `[0]!'Named 4, "!"'`, the existing click driver successfully passed the argument to Named. The failure is in assigning the action. Longer strings such as `Go!` fail too. No assumption about Excel is required.

## Why

`crates/calc-host/src/automation/drawing_facts.rs:342–359,1576` splits the assignment at the last exclamation mark, including one in a quoted argument. It then quotes everything before that mark as a workbook name, doubling the apostrophe. `crates/calc-host-vba/src/command.rs:744–755,1051–1068` receives that altered string while resolving the click.

Check shapes using the same setter, `crates/calc-host/src/automation/registered_macros.rs:208,258` and the bare-name test in `crates/calc-doc-model/src/drawing.rs:657–661`. The existing click test in `crates/calc-skin-host/tests/macro_pause.rs:2392–2446` supplies text arguments directly to the model. The test at line 2518 goes through OnAction with no arguments. Both tests passed on this build. Neither dc-s5kcf, dc-zu9zr, dc-jiaqa nor prior reviews I checked described this case.
