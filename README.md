# DNA Calc

The re-implementation of DNA Calc, an Excel-compatible calculation stack written in Rust: the libraries **CalcFunc** (worksheet functions), **CalcFml** (formula language and number formats), **CalcEngine** (dependency-based calculation), **CalcDoc** (`.xlsx`/`.xlsm` representation with round-trip fidelity) and **CalcHost** (the authoritative workbook model and skin contract), and **DNA Calc** (the grid and the other views: Board, Notebook, Model map and What-if). **DNA Calc - Formula Explorer** is its standalone formula-only build. Excel only. Windows, Linux and the browser (wasm) from the first version.

## Goal

**Compatible with Excel for Windows, on every platform.** A workbook, with its macros and add-ins, is meant to
work the same on Windows, Linux, the Mac and in the browser. On a Mac too, the model is Excel for Windows and
not Excel for Mac ([why](docs/design/MACOS_POLICY.md)).

## Where to start

- `docs/plan/ROLLOUT_BRIEF.md`: the plan in ten minutes, the graph, the roll-out sequence.
- `docs/plan/DNA_CALC_REIMPLEMENTATION_PLAN.md`: architecture, decisions, API sketches, milestones, risks.
- `AGENTS.md`: the operating contract for everyone working here, human or agent.
- The work queue is the `br` tracker in `.beads/`: `br ready` shows what can start.

## Status

DNA Calc opens Excel workbooks, calculates them with its own engine, edits them and saves them, and runs VBA
macros and add-ins. Parts of Excel are still missing or differ; the tracker lists the known ones.

- **In the browser:** [the workbook app](https://dnacalc.com/app/) is a preview and the
  [Formula Explorer](https://dnacalc.com/onecalc/) is live.
- **On Linux, in a window:** the same desktop app as on Windows, with macros, forms and add-ins.
  [docs/guide/LINUX.md](docs/guide/LINUX.md) goes from installing it to an add-in of your own.
  [Download the preview](https://github.com/DnaCalc/DnaCalc/releases/tag/linux-v0.3.0).
- **On the Linux command line:** `apps/dnacalc` recalculates workbooks, compares them with the values Excel stored,
  edits cells, and runs macros and add-ins.
- **On Windows:** the desktop app is a preview.
- **On the Mac:** not yet offered. It built and ran on one Mac on 25 December 2026. If you have a Mac, start with
  [docs/plan/MAC_PLAN.md](docs/plan/MAC_PLAN.md): what to install, how to build, what is missing, in which order.
  Pull requests for the Mac and results of tests on a Mac are welcome, failures too:
  [how to send them](docs/plan/MAC_PLAN.md#how-to-send-us-what-you-find).

Macros and add-ins do not run until you allow them. You decide how much they may do with one setting,
[macro security](docs/user/macros.md), and [which add-ins load](docs/user/add-ins.md) depends on the system. If you know Excel,
[docs/user](docs/user/README.md) introduces what else is new.

If you use an AI agent, [the skill for agents](deploy/agent-skill/dnacalc/SKILL.md) tells it how to work with DNA Calc. It is also at
[dnacalc.com/SKILL.md](https://dnacalc.com/SKILL.md). DNA Calc needs no AI and calls no AI service.

How the functions compare with Excel, with the numbers behind it: [dnacalc.com/status](https://dnacalc.com/status/).
Tests run on our own machines; the GitHub workflow is switched off.

## Legacy sources

The previous implementation (OxFunc, OxFml, OxCalc, OxDoc, DnaTreeCalc and related repositories under the `DnaCalc` organization) is the port source for this one. Those repositories are read-only inputs; `infra-m0.4` pins the exact commits and files each bead ports from.

[Foundation history](docs/history/foundation/README.md) traces the earlier designs,
Excel evidence, and decisions that led to the reimplementation.
