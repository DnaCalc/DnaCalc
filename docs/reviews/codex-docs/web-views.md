# The web first-steps guide directs newcomers to a different set of views

**Confusion during first use.** Draft `docs/user/dna-calc-web.md`, repository `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`. Published site build `742bcbf990a13006419b098bec3eeff7401392e2` on 29 December 2026.

1. Start with the draft’s §3, “Six skins over one workbook”. Look up how to open the dependency graph or audit a list of formulas.
2. Compare the names with “Other ways to look at a workbook” in `docs/user/README.md` and the public [Views page](https://dnacalc.com/views/).
3. Check the registrations in `apps/dna-calc-preview/src/bin/dna-calc-preview-web.rs` and the two application folders cited as the draft’s evidence.

**Observed** — The draft points to six masthead buttons and lists Atlas, Tree, Canvas and Ledger alongside Grid and Notebook. The other two introductions describe a menu at the top right with Grid, Board, Notebook, Model map and What-if. The web entry point installs the latter views. The draft’s cited `apps/dna-calc` and `apps/dna-calc-worker` directories do not exist here. The root README’s opening description also still names tree and canvas.

**Expected** — Identify the currently registered views and how to reach them consistently. Someone following the graph example needs the name Model map. Distinguish any earlier builds that the six-button instructions describe.

**Reproduction** — 2/2 fresh documentation checks with independent site fetches and catalogue reads. This concerns conflicting descriptions. I did not check browser shortcuts or the rendered UI.
