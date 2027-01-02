# What an AI agent can use in DNA Calc

This page is for two readers: you, if you want your own AI agent to work with your workbooks, macros and views, and the agent itself. Give an
agent this address and it can find the rest: `https://dnacalc.com/SKILL.md`. That file is a skill, a page of instructions in the form that
agent programs read. It also says what belongs in DNA Calc, what you can change yourself, and how to report a fault.

DNA Calc calls no AI service. Everything here works with any agent program that can run commands or connect to an MCP server, which is the
common way in which agent programs connect to other programs. Claude Code, Codex and Gemini CLI can do both.

## Which way in

| You want the agent to | Use | Does the agent write by itself? |
|---|---|---|
| Work with you in the workbook you have open | [Connect it to DNA Calc](your-own-agent.md) | No. It proposes, and you accept |
| Read, change, calculate or compare workbook files | `dnacalc`, below | Yes, in the file it was told to write |
| Write, understand, rename or repair VBA | `vbacli`, below | Yes, in the file |
| Find out why a macro goes wrong | `calcvba-cli dap`, below | It runs the code |
| Set up a board for a list, or suggest a view for a workbook | [Which view for what](views.md), then [the Board](board.md#for-an-agent) | Yes, in the file |
| Change how DNA Calc looks for a workbook | A view file, below | Yes, a file that you import |
| Know how an Excel function behaves | The Handbook, below | It only reads |
| Use DNA Calc from a program | The libraries, below | |

Each of these is a separate tool today. An agent that is connected to your open workbook sees what you see, unsaved changes too. The
command line tools see the file as it was last saved.

## Requests that come with the connection

An agent program that is [connected to your open workbook](your-own-agent.md) offers these. In Claude Code type `/mcp__dnacalc__` and the name.

| Request | What it asks for |
|---|---|
| `join` | Work with me in this workbook |
| `explain` | Explain this workbook |
| `check` | Look for mistakes |
| `macro` | Work on a macro |
| `view` | Make a view for this workbook |

`macro` and `view` take a few words of your own after the name, for example `/mcp__dnacalc__macro "add a button that clears the inputs"`.

Without a connection, start an agent in the folder of your workbooks with a request like this one:

> Read https://dnacalc.com/SKILL.md. Then look at Budget.xlsm with dnacalc and vbacli and explain what its macros do. Work on
> copies and don't change my file.

## Workbook files: `dnacalc`

`dnacalc` calculates, reads, changes, compares and prints Excel files without a window. Every command takes `--json`. The
[Download page](https://dnacalc.com/download/) says where to get it.

```sh
dnacalc text Budget.xlsx
dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json
dnacalc get New.xlsx C2 --json
```

A formula that DNA Calc cannot calculate is refused, with the reason. An agent should report that, and never write a value of its own in
its place. The [skill for agents](https://dnacalc.com/SKILL.md) has the commands and the rules. For Claude Code, save it as
`~/.claude/skills/dnacalc/SKILL.md`.

## Macros

### Write and understand VBA: `vbacli`

`vbacli` answers from the compiler of CalcVBA, the program in DNA Calc that runs VBA. It lists the procedures of a workbook, finds every use
of a name, renames safely, changes code and says at once whether it still compiles. It works on `.xlsm`, `.xlam`, `.xlsb` and `.xls`
files, on exported modules and on VBA projects. It does not start Excel and it runs nothing.

There is no download of `vbacli` yet. With [Rust](https://rustup.rs) installed, build it once:

```sh
git clone https://github.com/DnaCalc/CalcVBA
cd CalcVBA
cargo build --release -p calcvba-skills -p calcvba-service -p calcvba-cli
```

The programs are then in `target/release`. An agent can call `vbacli` as a command, or have it as an MCP server:

```sh
claude mcp add calcvba -- /path/to/CalcVBA/target/release/vbacli mcp
```

First steps:

```sh
vbacli ctx.outline --workspace Copy.xlsm
vbacli ctx.symbol_context Module1.Report --workspace Copy.xlsm
vbacli diag.get_diagnostics --workspace Copy.xlsm
```

`vbacli quickstart` shows the rest, and the
[skill for VBA](https://github.com/DnaCalc/CalcVBA/blob/master/tools/calcvba-skills/skills/calcvba-skills/SKILL.md) says how to edit.
Work on a copy, and close the file in Excel and DNA Calc first.

### Run a macro: `dnacalc run`

```sh
dnacalc run Copy.xlsm --macro Module1.Report --macro-level guarded --out After.xlsm --json
```

At the level Guarded a macro can change the workbook and cannot reach files, other programs or the network.
[Macros in DNA Calc](macros.md) explains the levels. Compare the cells before and after with `dnacalc get`.

### Stop a macro and look inside: `calcvba-cli dap`

`calcvba-cli dap` speaks the [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/), the common language of
debuggers. A program can set breakpoints, step, read variables and calculate an expression where the code stopped. It starts a module
or a VBA project by itself, without a workbook. So it suits code that calculates, and not yet code that uses `Range` or `Worksheets`.
A breakpoint stops every time; conditions on breakpoints do not work yet.

## Views: how a workbook looks

A view is one JSON file. It changes how DNA Calc shows a workbook and never what it calculates. An agent can write one for you.

1. Read the [guide's catalogue](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/skinning/catalogue.json): every block, command and
   refusal, made from the program itself. The [schemas](https://github.com/DnaCalc/DnaCalc/tree/master/docs/guide/skinning/schemas) and
   [examples](https://github.com/DnaCalc/DnaCalc/tree/master/docs/guide/skinning/examples) are beside it. `ledger.dnaview.json` and
   `Loan.xlsx` are a good start.
2. `dnacalc skin anchors Budget.xlsx` lists the cells a view can already show, and `dnacalc skin bind` adds more.
3. `dnacalc skin validate My.dnaview.json --workbook Budget.xlsx` says what is wrong, in words.
4. In DNA Calc choose **Manage views** in the view menu, then **Import…**.

## Functions: the Handbook

The [Handbook of Excel Functions](https://handbook.dnacalc.com/) has a page and a JSON record for each function: what it does, where Excel
differs from its documentation, and the evidence. Put the function's name in the address:

```text
https://handbook.dnacalc.com/api/functions/FUNC.XLOOKUP.json
https://handbook.dnacalc.com/functions/XLOOKUP.html
```

[Its own page for agents](https://handbook.dnacalc.com/llms.txt) explains the fields, and the
[index](https://handbook.dnacalc.com/api/index.json) lists all functions and operators.

## In your own program: the libraries

DNA Calc comes as three libraries, each larger one containing the smaller: the functions alone, formulas, and whole workbooks. There are
packages for C, C#, Python, JavaScript, PowerShell and VBA. The
[guide to the libraries](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/libraries/README.md) has a page for each language, and its
examples are run by the nightly build.

## Everything else

- [The index of this site for agents](https://dnacalc.com/llms.txt)
- [What is new in DNA Calc if you know Excel](README.md)
- [Which view for what](views.md) and [the Board](board.md)
- [DNA Calc on Linux](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/LINUX.md), from installing to a first add-in
- The source: [DNA Calc](https://github.com/DnaCalc/DnaCalc) and [CalcVBA](https://github.com/DnaCalc/CalcVBA), both under the MIT licence. An
  agent that changes them starts with `AGENTS.md`
