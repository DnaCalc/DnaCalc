# dnacalc.com: site plan, third draft (dc-6q2k.1)

Draft for the owner, 2026-12-02, at master `5ae0798f4`. It replaces the planning parts of
[SITE_PLAN.md](SITE_PLAN.md) (2026-11-13) and [SITE_PLAN_DRAFT_2026-11-23.md](SITE_PLAN_DRAFT_2026-11-23.md).
Nothing under `docs/site/pages/` or `tools/xtask-harness/src/site/` was edited, and nothing is published.
Figures come from files in the repository and tracker output on the date above; each names its source.

## 1. What changed since the 2026-11-23 draft

- `dnacalc.com` serves the `content` site since 2026-11-27 (`deploy/site/published.json`, release
  `20261127T063759Z-1d259cd4a9ec`). The apex is no longer the web app; the app is at `/app/`, and the
  Classic grid preview at `/app/preview/`.
- The home page was rewritten (`dc-t2ihk`, `0b9c6c309`) around five pillars with their own pages:
  `/views/`, `/automation/`, `/engine/`, `/platforms/`, `/agents/`. The 2026-11-23 draft's items 1 and 2
  (hero button to a "Not yet published" page; "Preview downloads") are fixed: the hero button now opens
  `/app/`.
- Microsoft's function text is no longer shipped; apps show our own description and a link (`dc-5893n`).
- Function Bank full: 4,784,880 of 4,794,410 recorded Excel answers matched (99.80%), 506 functions,
  435 exact (`crates/calc-func/witness-status.tsv`, summed from the file). On 2026-11-23 it read
  4,768,604 of 4,794,724 (99.46%), 436 exact. Pinned: 40,763 of 40,872 (99.73%), 284 rows.
  Exact count dropped by one: some function moved out of "exact" as new rows arrived; the owning
  bank bead should be asked which (not investigated here).

## 2. Still wrong on the live pages (checked in the repository today)

| # | Where | What it says now | Fix |
|---|---|---|---|
| 1 | `pages/web.html:5` | Button "Open local preview" | "Open DNA Calc in your browser" (`/app/`) |
| 2 | `pages/status.html:3`, `marketing.rs:1007` | "local preview", "Local site preview, including both apps" on a published site | "Published site build" when it matches `published.json` |
| 3 | `docs/site/layout.json:2` | `browser_app_url` = `app.dnacalc.com`; `deploy/caddy/sites.caddy` has no such block | Owner decision D1 |
| 4 | nav (`marketing.rs:107`) | `Blog` is in the bar; all 7 posts in `docs/site/blog/` are drafts, so `/blog/` is empty; 9 finished `/articles/` pages are not in the bar | Owner decision D3 |
| 5 | `pages/download.html`, `downloads.rs:172` | Every row "Not yet published" (installers `dc-fk66.2`, `dc-fk66.3` open) | Add "Run it today" block (`/app/`, `/onecalc/`, `dnacalc` from source) above the table |
| 6 | `RELEASES.md` vs `release-notes/next.md` | Corpus 78,162 and 78,167 of 78,296; bank figures also older than the tsv | Regenerate both from one pinned commit before the next release notes |

## 3. Audiences and the page for each

| Audience (owner list, `dc-6q2k`) | Lands on | Then | Page message in one line |
|---|---|---|---|
| Windows Excel users wanting an alternative (top) | `/` -> `/desktop/` | `/automation/`, `/download/` | Opens your workbooks, runs your VBA and XLL add-ins; Windows preview today |
| People who try before installing | `/` -> `/app/` | `/web/`, `/views/` | Opens an .xlsx in the browser; nothing is uploaded |
| Add-in and VBA authors | `/onecalc/` | `/developers/addins/`, `/developers/vba/` | Test a function against Excel's answers without Excel |
| Reviewers, auditors, CI | `/engine/` | `/status/`, `/agents/` | `dnacalc diff book.xlsx`; every refusal counted as a failure |
| Embedders of the engine | `/developers/` | `/developers/engine/` | Crates exist, rustdoc done (`dc-z94tt` closed), unpublished (`publish = false`) |
| Linux and macOS users | `/platforms/` | `/download/` | Linux runner and tarball/deb accepted on ubuntu:26.04; Linux desktop explored; macOS one day |
| The curious | `/handbook/`, `/play/`, `/articles/` | `/blog/` | How each function really behaves; games; last-bit stories |

Pages that exist: home, desktop, web, views, automation, engine, platforms, agents, onecalc, developers
(+ addins, vba, engine), handbook, play, download, status, about, licence, plus `/articles/`, `/help/classic-grid/`.
No new top-level page is needed. Proposed content changes only:

- **`/desktop/`**: keep the coverage table in step with the tracker. Open today: Page Setup `dc-971p.57`
  (in progress), drawing layer `dc-zjsg`, charts and dialog sheets `dc-hc85`, page-route event timing
  `dc-1nbp.3.1`, Enron coercion `dc-3k5n` (about 7,500 cells, 35 workbooks). Closed and to be shown as
  working: workbook events, AutoFilter, row sorting (`dc-1nbp.3`, `dc-971p.37`, `.38`).
- **`/onecalc/`**: two columns, "In the browser" (formulas, parts, trace; no XLL) and "On Windows desktop"
  (adds .xll/.xlam in an isolated surrogate; `As Range`, `Caller`, `ThisCell` are typed refusals).
- **`/automation/`**: the figures table is dated 2026-11-11/12; refresh from `baseline.json` and the next
  Windows cross-build run before the next publish.
- **`/engine/`**: CLI first (non-Rust readers), crates second.
- **`/developers/`**: one line on the exposed COM, C API and Office.js faces as "in progress, `dc-17spk`".
- **`/handbook/`**: CC BY 4.0 line and a link to `/articles/`.
- **`/play/`**: refresh the `docs/fun` footers and brochure figures dated 2026-11-12.

## 4. Navigation

Today: Home, Views, Automation, Engine, Platforms, Agents, Formula Explorer, Developers, Handbook,
Blog, Download (11 items, plus footer About, Licence, Status, Build record). Proposal, 8 items:

1. Home
2. Views (`/views/`): one workbook, five views; Classic preview live
3. Automation (`/automation/`)
4. Engine (`/engine/`): includes Agents as a section; `/agents/` stays reachable from Engine and the footer
5. Platforms (`/platforms/`): includes the browser app (`/web/`) and Windows desktop (`/desktop/`)
6. Formula Explorer (`/onecalc/`)
7. Learn (`/articles/`, with Handbook, Playground and Blog as sub-links until posts are published)
8. Download (`/download/`)

Footer: Developers, Handbook, Playground, About, Licence, Status, Build record, llms.txt.
Reason: eleven top-level words wrap on a narrow window, Blog is empty, and two of the pillar pages
(Agents, Platforms) are views of the same engine. If the owner prefers the current bar, minimum fix is
D3 only.

## 5. Copy rules (every page)

- A claim names a count from a tool run, with its date and commit; fail = mismatched + refused (+ missing).
- "Runs your VBA and XLL add-ins" stays labelled "preview" until the signed installer and clean-machine
  install test close (`dc-fk66.2`, `dc-fk66.3`).
- Views other than Classic are labelled "In build" until they open in `/app/`.
- "Nothing is uploaded" on `/web/` is stated with its basis: the page's CSP is `connect-src 'self'`
  (`deploy/caddy/headers.caddy`); the smoke run must still confirm the app makes no other request.
- No claim of "production ready", no Excel internals; clean-room rule applies to articles too.

## 6. Decisions for the owner

- **D1.** Keep the app at `dnacalc.com/app/` (works today; remove `browser_app_url` from `layout.json`),
  or add DNS and a Caddy block for `app.dnacalc.com`? Recommended: keep `/app/`.
- **D2.** Hero: the button already opens `/app/`. Keep Windows users first in the copy below it?
  Recommended: yes, as the owner direction says.
- **D3.** Nav: take the 8-item bar, or keep 11 and publish the first blog post (`what-is-dna-calc`)
  before `Blog` stays in the bar? Recommended: 8 items.
- **D4.** Figures before signed installers: shown with date and "preview". Recommended: yes.
- **D5.** About names the project only (working answer of 2026-11-21). Confirm.
- **D6.** Videos (`dc-6q2k.14` scripts exist): record after the signed MSIs or now from the unsigned
  cross-build? Recommended: after.

## 7. What is open and who owns it

Page edits in sections 2 to 4 after the owner answers D1 to D3: `dc-ks7ni` (new). Developer guides:
`dc-6q2k.10`. Installers: `dc-fk66.2`, `dc-fk66.3`. Blog publication and video recording wait for the
owner's approval (drafts exist; their beads `dc-6q2k.13`, `.14` are closed).
