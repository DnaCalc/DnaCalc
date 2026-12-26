# CalcFunc: Excel's functions in your code

CalcFunc is DNA Calc's library of Excel worksheet functions. You give it values, and it answers
with Excel's semantics and nothing more. When a case is not built yet, it returns a typed
refusal that names what is missing, never a guessed number. The same functions run the
[Formula Explorer](/onecalc/), the browser app and the Linux runner.

## What you can use, and its status

Status words: **Internal** means there is no compatibility commitment. **Experimental** means
pin the version or commit and expect changes between previews. **Supported** means the owner
has approved a compatibility contract; no surface is Supported yet.

| Surface | Status | Where |
|---|---|---|
| A link to a formula in the Formula Explorer | Experimental | [The link](/developers/calcfunc/#links) |
| The `dnacalc` runner for Linux x86-64 | Experimental | [The runner](/developers/calcfunc/#runner) |
| Rust crates (`calc-func`, `calc-value`) | Experimental, unpublished: pin a commit | [Rust](/developers/calcfunc/#rust) |
| Libraries for C, Python, .NET, PowerShell, JavaScript and VBA | Experimental: [version 0.2.0](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.2.0) | [The libraries](/developers/calcfunc/#libraries) |
| Embedding the Formula Explorer | Internal | [Embedding](/developers/calcfunc/#embedding) |

## A link to a formula {#links}

This link opens a formula with its answer:
`https://dnacalc.com/onecalc/#f=%3DROUND%282.345%2C2%29`.
Everything after the `#` stays in the browser; it is never sent to a server.

Write the formula as UTF-8, percent-encoded: letters, digits and `- _ . ~` stay as they are and
every other byte becomes `%XX`. Further keys follow, joined with `&`:

| Key | Meaning | Example |
|---|---|---|
| `f` | The formula | `f=%3DSUM%281%2C2%29` |
| `in.<name>` | A named input; its value is an Excel constant (one key per input) | `in.rate=6.5%25` |
| `fmt` | Number format code (default `General`) | `fmt=0.00` |
| `loc` | Locale (default `en-US`) | `loc=de-DE` |
| `d1904` | `1` for the 1904 date system | `d1904=1` |
| `legacy` | `1` for the legacy formula form (implicit intersection) | `legacy=1` |
| `calc` | `auto` or `enter`: when the Explorer calculates | `calc=enter` |
| `hdr` | `1`: number the rows and columns of an array answer (plain by default) | `hdr=1` |
| `view` | Open a view: `steps`, `look`, `display`, `inputs`, `functions` | `view=steps` |
| `from` | Where the link came from: `daily:<id>`, `handbook:<NAME>`, `start:<n>`, `plate:<id>` | `from=handbook:ROUND` |
| `g` | A daily puzzle choice, by its index | `g=2` |
| `guess` | `1`: hold a daily puzzle's answer back until the reader guesses | `guess=1` |
| `fn` | The function to show beside the formula | `fn=PMT` |

Settings at their default are left out. Unknown keys are ignored. The Explorer's Share button
writes the same form.

## The runner {#runner}

The `dnacalc` runner recalculates whole workbooks on Linux x86-64. Download the
[site sample](/sample.xlsx) as `book.xlsx`, change one input, then read it back by the same
qualified address:

```text
dnacalc set book.xlsx 'Data!A1' 3 --out edited.xlsx
dnacalc get edited.xlsx 'Data!A1' --json
```

An unqualified address names the first sheet. `--json` writes one JSON document. The exit
status is 0 when done, 1 when cells differ or were refused, and 2 for a usage error or a
refusal. More in [Engine and runner](/developers/engine/).

## Rust {#rust}

Resolve a function in the catalogue and call it with `calc_func::invoke`. This is the crate's
own documentation example, compiled and run as a doctest at the commit this page was built from
({{commit}}):

```rust
{{calcfunc_invoke}}
```

The crates are unpublished. Depend on the repository at a pinned commit. The crate contract is
[`crates/calc-func/CONTRACT.md`](https://github.com/DnaCalc/DnaCalc/blob/master/crates/calc-func/CONTRACT.md).

## Python, C#, JavaScript and more {#libraries}

The libraries calculate Excel's functions, formulas and whole workbooks in your own program, with no
Excel and no Office. Download them from
[the release on GitHub](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.2.0). They are a
trial, so names can still change. They are not on PyPI, NuGet, npm or the PowerShell Gallery yet: a
package there with such a name is not ours.

| You write | You need | Guide |
|---|---|---|
| C or C++ | Linux x86-64, or Windows 64-bit or 32-bit | [C](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/c.md) |
| Python | Python 3.10 or later | [Python](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/python.md) |
| C# or another .NET language | .NET 10 | [C#](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/csharp.md) |
| PowerShell | PowerShell 7.6 or later | [PowerShell](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/powershell.md) |
| JavaScript or TypeScript | A browser, or Node 20 or later | [JavaScript](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/javascript.md) |
| VBA | The C package, which contains `DnaCalc.bas` | [VBA](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/vba.md) |

There are no builds for the Mac or for ARM processors yet, except JavaScript, which runs on any system.
[What holds in every language](https://github.com/DnaCalc/DnaCalc/blob/libraries-v0.2.0/docs/guide/libraries/README.md)
is the page to start with.

The monthly payment on a loan of 250,000 over 240 months at 9.25% a year is 2289.67 in each of them:

```python
from dnacalc.functions import PMT

print(round(PMT(0.0925 / 12, 240, -250_000), 2))
```

```csharp
using DnaCalc;

using DnaCalcFunctions excel = new();
Console.WriteLine($"{excel.PMT(0.0925 / 12, 240, -250_000):F2}");
```

```javascript
import { PMT } from "dnacalc/functions";

console.log(PMT(0.0925 / 12, 240, -250_000).toFixed(2));
```

## Embedding the Formula Explorer {#embedding}

**Internal.** The site mounts the Explorer from the `dna-onecalc` browser bundle
(`skin0::mount`, which mounts `dna_shell::formula` and the Explorer view). There is no component
contract yet, and the site's response headers block framing (`frame-ancestors 'none'`). A
proposed JavaScript component would take a host element, an initial formula and inputs, report
each answer as a typed value, a diagnostic with its span or a refusal, and unmount on disposal.
That is a design proposal. Until then, link to a formula with the [link](/developers/calcfunc/#links) above.

## For agents

- This page has a Markdown edition at [/developers/calcfunc/index.md](/developers/calcfunc/index.md),
  and [/llms.txt](/llms.txt) indexes the site.
- The Handbook of Excel Functions lists every function in
  [`api/index.json`](https://handbook.dnacalc.com/api/index.json), with one record per function
  named by its catalogue ID, such as
  [`FUNC.ROUND.json`](https://handbook.dnacalc.com/api/functions/FUNC.ROUND.json).
