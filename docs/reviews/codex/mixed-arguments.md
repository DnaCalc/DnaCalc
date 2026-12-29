# Naming a PowerShell argument can silently drop an amount

**Open · 2026-12-29 · DNA Calc libraries**

`Invoke-DnaFunction SUM -number1 3 175` gives **3 instead of 178**. Naming just the condition of an IF can make the amount for the false branch appear when the condition is true. Neither call reports that it discarded an argument.

## Reproduce

From the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh mixed-arguments
```

With [0.3.1](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1) installed, run `pwsh -NoProfile -File docs/reviews/codex/cases/mixed-arguments.ps1`. The [case](cases/mixed-arguments.ps1) compares these calls and then replaces 175 with 92.

| Arguments to `Invoke-DnaFunction` | Expected | Actual |
|---|---:|---:|
| `IF $true 175 3` | 175 | 175 |
| `IF -logical_test $true -value_if_true 175 -value_if_false 3` | 175 | 175 |
| `IF $true 175 -value_if_false 3` | 175 | 175 |
| `IF -logical_test $true 175 3` | 175 | **3** |
| `SUM -number1 3 -number2 175` | 178 | 178 |
| `SUM -number1 3 175` | 178 | **3** |

With 92, the last two mixed calls still give 3 while the controls give 92 and 95. The [command help](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L46-L59) offers names and positions. [PowerShell binds named parameters first](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_parameter_binding?view=powershell-7.6), then positional arguments to unbound positions. An ordinary PowerShell function with those three IF parameters selected 175 and 92. Even if mixing were unsupported, a refusal would leave no doubt that the script needs changing. Neither number can be omitted from the sum and still answer the call.

## Where the value disappears

The [module](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L76-L109) collects the unnamed arguments into one list, then writes the named ones over their corresponding slots. The IF list starts as `175, 3`. The true condition replaces 175, leaving `$true, 3` for the function. `POWER -number 2 3` exposes the same loss as a refusal for one argument instead of two. Check calls that put the first argument on the pipeline too.

Tested the release and clean isolated master `588c3093ff7ac2e9d9e432896da5049fc68d2192`, Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405, PowerShell 7.6.9, default module settings (en-US). No workbook, external data, macros or random inputs. Checked earlier reports and the tracker. No Windows run.
