# Architecture

The target architecture of DNA Calc, from the review of October 2026.

Current documents (start with the summary):
- `SYNTHESIS_SUMMARY.md`: one page for the owner, with the open decisions.
- `SYNTHESIS.md` and `SYNTHESIS_APPENDIX.md`: the agreed target architecture and its detail.
- `BRIEFING.md`: scope and the owner's principles and rulings (section 4), which override the rest.
- `RECALC_CONTRACT.md`: the recalculation contract for the first end-to-end slice.
- `EXCEL_CALC_PROBES.md`: Excel calculation experiments that decide open points of the contract.
- `XLL_COM_HOSTING.md`: hosting .xll add-ins and the COM object model.
- `LINUX_ADDINS.md`: for add-in authors: C, Excel-DNA and Python (xlOil) add-ins built for Linux, what works and what doesn't.
- `ADDIN_PANES.md`: for add-in authors: the ways to build a pane for Excel and DNA Calc.
- `CUSTOM_TASK_PANES.md`: custom task panes with WebView2 in Excel, the Windows app, Linux and the browser, and which of Office's faults in them we copy.
- `PORTING_FORMS.md`: for add-in authors: Windows Forms panes and dialog boxes in DNA Calc, with their Designer files unchanged.
- `ADDIN_SURROGATE.md`: the process boundary for native add-ins (one surrogate per session, commit point, failure and unload rules).
- `CODE_EXECUTION_POLICY.md`: the macro security levels (Off, Guarded, Unguarded) across VBA, native
  add-ins and JavaScript, and the CalcVBA hosting interface (draft for the owner).
- `FUNCTION_CATALOGUE.md`: what the function catalogue declares, the name space, entry checking and
  localised names.
- `ASYNC_IN_CELLS.md` and `ASYNC_PARITY_TEST_SUITE.md`: the shared asynchronous/pushed-value substrate across XLL async, COM RTD, JS async, and JS streaming, and its three-tier Excel parity test suite.

`review-2026-12-engine/` holds the engine review of December 2026 (calc-engine and calc-fml: findings, measurements,
formal models, specialisation) as the owner supplied it, in Markdown and as a page. Its `README.md` is the campaign that follows from it: the state of each finding, the order of work and the baselines.

`review-2026-10/` keeps the record of how the synthesis was reached: the foundation risk audit
(`risk-*.md`), library research, ideas recovered from the early Foundation plans, four independent
drafts (Opus 5.5, Fable 5.1, GPT-Astra 6, Gemini 4 Argon), two review rounds, and the GPT-6 Pro
questions and answers (symbolic search, VBA hosting, red-team, calculation semantics, Excel quirks,
strategy and validation, recalculation contract). Paths inside these files refer to their original
working folder, `C:\Work\DnaCalc\parked\arch-review\`. The records are verbatim
except that two words the project does not use were replaced with neutral ones (check, latch).
