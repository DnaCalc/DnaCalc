# CalcFunc: Excel's functions in your code

CalcFunc is DNA Calc's library of Excel worksheet functions. You give it values, and it answers
with Excel's semantics and nothing more. When a case is not built yet, it returns a typed
refusal that names what is missing, never a guessed number. The same functions run the
[Formula Explorer](/onecalc/), the browser app and the Linux runner.

## What you can use, and its status

Status words: **Internal** means there is no compatibility commitment. **Experimental** means
pin the version or commit and expect changes between previews. **Supported** means the owner
has approved a compatibility contract; no surface is Supported yet. **Planned** means designed,
not built.

| Surface | Status | Where |
|---|---|---|
| A link to a formula in the Formula Explorer | Experimental | [The link](/developers/calcfunc/#links) |
| The `dnacalc` runner for Linux x86-64 | Experimental | [The runner](/developers/calcfunc/#runner) |
| Rust crates (`calc-func`, `calc-value`) | Experimental, unpublished: pin a commit | [Rust](/developers/calcfunc/#rust) |
| Python, .NET and JavaScript libraries | Planned (dc-dfl.2.2, dc-dfl.2.3, dc-dfl.2.4) | [Design sketches](/developers/calcfunc/#planned) |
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

## Python, .NET and JavaScript: design sketches {#planned}

These libraries are **Planned** and do not exist yet. The sketches below show the shape the
[formula evaluator design](https://github.com/DnaCalc/DnaCalc/blob/master/docs/design/calcfunc-formula-evaluator.md)
describes: a caller supplies formula text, a cell address, an immutable workbook snapshot and
options, and one call evaluates one expression. Names will change.

```python
# Design sketch (Planned, dc-dfl.2.2). Not available.
book = calcfunc.Snapshot({"Sheet1": {"A1": 0.065, "A2": 360, "A3": 250000}})
value = calcfunc.evaluate("=PMT(A1/12, A2, -A3)", at="Sheet1!B1", workbook=book)
```

```csharp
// Design sketch (Planned, dc-dfl.2.3). Not available.
var book = Snapshot.Of(("Sheet1", "A1", 0.065), ("Sheet1", "A2", 360), ("Sheet1", "A3", 250000));
var value = CalcFunc.Evaluate("=PMT(A1/12, A2, -A3)", at: "Sheet1!B1", workbook: book);
```

```javascript
// Design sketch (Planned, dc-dfl.2.4). Not available.
const book = snapshot({ Sheet1: { A1: 0.065, A2: 360, A3: 250000 } });
const value = evaluate("=PMT(A1/12, A2, -A3)", { at: "Sheet1!B1", workbook: book });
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
