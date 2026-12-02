# Offer design: anonymous, registered, paid, and what stays open (dc-o6x1p)

A decision paper for the owner, written 2026-12-02 against master `f39404a4f`. It is design only:
no account, price, key, billing code or published page comes from it. Nothing here goes live, and
no price is published, without the owner's yes (bead dc-o6x1p, owner rules).

It builds on the first draft of 2026-11-28 (`codex-runs/of1/offer-design.md`, summarised in the
bead) and takes these owner decisions as fixed:

- **2026-11-29:** the CalcFunc bindings for Python, .NET and JavaScript stay MIT like the Rust
  crates. The paid offer is support, LTS releases, the provenance dossier (dc-96l) and an OEM
  support tier, never access to code.
- **2026-11-28, decision 3:** XLLs reach Linux and macOS by recompiling the customer's C source
  against our C API (dc-ljnou, closed), not by emulating Windows binaries.
- **2026-11-03 (dc-ysl.7):** Supabase owns login and account data; only Supabase talks to Stripe;
  agents never handle keys; the calculation libraries stay unaware of accounts.
- **2026-12-01 (`CLEAN_ROOM.md`):** we learn Excel only through its public interfaces.

Figures quoted from other documents carry their source. Costs are shapes, not quotes: no supplier
price list was checked for this paper, and section 7 says which ones to check before a decision.

## 1. The short version

| Tier | Who | What they get | What it costs us |
|---|---|---|---|
| Open | anyone, no contact with us | the MIT source and crates, the CC BY handbook content, recorded Excel answers | nothing beyond the repositories |
| Anonymous | a visitor | both web apps, the handbook, the playground, desktop and runner downloads; workbooks never leave the machine | static hosting on the host we already run |
| Registered, free | someone with a login | sync of their own small things, published links, contribution credit, fix notices, a small API and report quota | one Supabase project, storage that grows with users, abuse handling |
| Paid | a company, mostly | work we do or run for them: reports on their workbooks, a calculation API, support and LTS with the provenance dossier, builds of their VBA and XLL sources, consulting | compute per job, and our time |

The rule that separates the tiers: **calculating is never gated.** Anything that runs on the user's
own machine (browser, desktop, runner, crate) is free and needs no account. An account exists only
where something must be stored or attributed on our side. Money is asked only where we spend
compute or time on the customer's behalf, or carry an obligation (a response time, a release kept
patched, a signed statement of provenance).

Recommended build order: (1) wording, privacy and terms pages; (2) accounts with the two cheapest
registered features; (3) workbook reports, the first paid service; (4) support and LTS plans, sold
by invoice; (5) the calculation API; (6) VBA and XLL build services. Section 6 gives the reasons.

## 2. What exists today

The offer has to rest on what ships, so this is the inventory, with its state.

| Thing | State on 2026-12-02 | Source |
|---|---|---|
| DNA Calc web app, dnacalc.com | live, release `20261123T180206Z-8416340e6a61` | `deploy/site/published.json` |
| Formula Explorer web, onecalc.dnacalc.com | live, release `20261109T052737Z-c27d1c615516` | same |
| Site content pages (19 pages) | live, release `20261127T063759Z-1d259cd4a9ec` | same, `docs/site/pages` |
| Handbook, handbook.dnacalc.com | live and static; `/api/eval` and `/api/contributions` answer 503 "not being collected yet" | `deploy/caddy/handbook.caddy` |
| Both desktop apps for Windows | zip and per-user MSI candidates, unsigned; installer and clean-machine test open (dc-fk66.2, dc-fk66.3) | `RELEASES.md` |
| Linux runner `dnacalc` | tarball and .deb built (dc-icq4.2); `recalc`, `diff`, `get`, `set`, `run`, `portability` | `RELEASES.md`, of1 draft |
| Engine crates | MIT, prepared for embedding (dc-qm0h closed), `publish = false` | `RELEASES.md` |
| CalcFunc bindings | designed; Python, .NET and JS packages open (dc-dfl.2.2, .2.3, .2.4) | tracker |
| CalcVBA | own repository, MIT; builds VBA into images, DLL, `.so`, exe and COM server | of1 draft, `CalcVBA/LICENSE` |
| Add-in hosting | Win64 XLL, Excel-DNA, xlOil and COM hosts in the desktop apps; portable C API dispatcher and `xlcall` header closed (dc-17spk.16, dc-ljnou); Add-in Cabinet open (dc-svxa0) | `XLL_COM_HOSTING.md`, tracker |
| Portability report | in progress (dc-4hzu2, dc-x8vql, dc-xy16l); CalcVBA static report open (dc-8svfs.1) | tracker |
| Touchstone | internal service that asks Excel on this PC and records answers; feeds the witness bank | `tools/excel-service/touchstone` |
| Parity figures | corpus 78,162 of 78,296 formula cells (commit `bb2f3d1b`); function bank 4,607,949 of 4,729,476 rows (commit `5ed48847`) | `RELEASES.md` section 5 |
| Accounts, billing, uploads | nothing exists; dc-ysl.7 open at P3 | tracker |
| Release streams and version | draft, in progress (dc-ysl.11); every product still says 0.1.0 | `RELEASES.md` |

Two facts shape everything after this. The sites send `connect-src 'self'`, so a page cannot send
a workbook anywhere, and that is a promise we already make. And the licence is already MIT, so the
code cannot be the product.

## 3. Open, and free for good

This is the base the other tiers stand on. Stating it as a commitment is itself part of the offer,
because a company adopting the engine needs to know the ground will not move.

**What it is.**
- The source of DnaCalc and CalcVBA, MIT. The crates, once the owner publishes them (dc-qm0h), and
  the Python, .NET and JavaScript bindings (dc-dfl.2.x), MIT.
- The Handbook's content under CC BY 4.0 and its generator under MIT, with its JSON and `llms.txt`.
- Recorded Excel answers: the witness bank and the catalogue captures. Recorded answers are facts
  and may be published (owner, 2026-10-31).
- The file format we write: plain `.xlsx` and `.xlsm` that open in Excel. No DNA Calc-only format,
  so nobody is locked in.

**Commitments to state publicly** (recommended wording for the licence page, owner to approve):
1. A released version is never relicensed. New versions of the engine, the function library and
   the bindings stay MIT.
2. No function, file feature or calculation result is held back for payers. The engine does what
   Excel does, for everyone.
3. Every paid service can be reproduced by a customer with the free tools, given their own
   machines and time. They pay for us running it, keeping it patched and answering for it.

**Cost to us.** Repository hosting, and the discipline of keeping commitment 3 true.

**Risks.**
- *A larger vendor takes the engine and sells it.* MIT allows it. The defences are the name, the
  evidence (the witness bank and Touchstone stay ours to run) and being the people who fix it.
  This was accepted with the 2026-11-29 decision.
- *Clean room.* The provenance dossier is only worth selling while every file's origin is clean,
  so dc-96l must close before any paid plan cites it.
- *Trademark.* See section 8; it applies to every tier.

## 4. Anonymous use: no account, nothing leaves the machine

**Features.**
- DNA Calc in the browser: open, edit, calculate and save Excel workbooks; the views (grid,
  notebook, tree, canvas and the others as dc-r67d5 lands them). VBA under the macro security
  modes (Off, Guarded, Unguarded; `docs/design/macro-security-modes.md`).
- Formula Explorer in the browser: one formula, its trace, its array result. Formula links that
  carry the formula in the URL fragment, which the server never sees.
- The handbook, all of it, with search and its machine-readable forms.
- The playground and progress pages (`docs/fun`), the blog, the status page.
- Downloads: both Windows desktop apps (which host XLL, Excel-DNA, xlOil and COM add-ins locally),
  the Linux runner, and later the Linux and macOS desktop builds. Signed, as soon as the owner
  has a certificate, and free (see question 3).
- The runner's reports on the user's own machine: `dnacalc diff` and `dnacalc portability` print
  the same findings a paid hosted report would, as JSON and text.

**Not offered to anonymous users:** anything that stores data on our side, any upload, any
server-side calculation. There is deliberately no anonymous "try the API" endpoint: it would be
the one thing a stranger could abuse at our cost.

**Cost to run.** Static files on dna-koderbot behind Caddy, which already serves all three sites.
The cost is bandwidth and the owner's time per publish. It does not grow with what users
calculate, because their own machines do the work. Downloads add bandwidth (an MSI per user per
release); if that grows, the downloads move to an R2 public bucket or a CDN.

**Risks.**
- *Privacy.* The strongest position we have: no analytics script and no cookie (a search of
  `deploy/` and `docs/site/pages` finds neither), `Referrer-Policy: no-referrer`, and a CSP under which the page cannot send a workbook out. Keep it literally true.
  The account module (section 5) must not weaken the CSP of the anonymous apps; that is the reason
  for question 5. Caddy access logs hold IP addresses: state the retention on a privacy page.
- *Clean room.* None beyond the products themselves: no Microsoft text, icons, fonts or templates
  in any build (`CLEAN_ROOM.md`, "Microsoft's text and assets").
- *Trademark.* The download and home pages are where over-claims creep in. Section 8.
- *Support load.* Anonymous users will report bugs with no way for us to reply. Give one public
  route (an issue form or an email address) and a status page that shows known gaps by function,
  so the common answer is already published. No promise of a reply at this tier.

**Order.** Already built. What remains is in other beads: signed installers (dc-fk66.2, .3), the
release streams (dc-ysl.11), the fresh UI (dc-r67d5). New work this paper adds: a privacy page and
a terms page (section 6, step 1).

## 5. Registered and free: an account where something must live on our side

An account is offered only where it is the natural home of the thing. None of these features
changes what the apps calculate, and the apps keep working when signed out.

| # | Feature | What the user gets | Needs |
|---|---|---|---|
| R1 | Fix notices | "Tell me when this is fixed" on a function, a mismatch or a refusal. An email when the bead behind it closes and the fix is published. | account; a table mapping subscriptions to beads; a mail sender |
| R2 | Contributions with credit | Handbook notes, corrections and example formulas, reviewed before they appear, credited by name. Replaces the 503 stub. | account; a review queue; contributor terms |
| R3 | Saved Formula Explorer sessions | Formulas, inputs and notes kept and synced across devices. Text only, a few kilobytes each. | account; row-level-secured table |
| R4 | Saved view settings | The `.dnaskin.json` sidecar and app preferences synced. Not the workbook. | as R3 |
| R5 | Published links | A read-only page made from a workbook the user chose to publish: a Notebook or App view at a link they can share and revoke. | M5 and M6 (dc-aje2v, dc-zh096); hosted page store; takedown route |
| R6 | Free quota for paid services | A few workbook reports and a small number of API calls a month, enough to evaluate before paying. | the paid services of section 6 |
| R7 | Opt-in workbook storage | A small number of small workbooks kept on our side, encrypted at rest, deletable. | storage; retention policy; question 4 |

**Cost to run.**
- One Supabase project, separate from CompSeek. The free plan may do for a private trial; a paid
  plan (a fixed monthly fee) is needed before real users, for backups and no pausing. Check the
  current plan list before deciding.
- A transactional mail sender for sign-in and R1 notices; a small monthly fee or free at low
  volume.
- Storage: R3 and R4 are negligible. R5 and R7 grow with users and are where cost and abuse live.
- Our time: reviewing R2 contributions, answering account and deletion requests, handling abuse
  reports on R5 pages. This is the real cost of the tier.

**Risks.**
- *Privacy.* The moment we hold an email address we hold personal data: a privacy notice, a
  deletion route that really deletes, a record of where data sits (Supabase region), and breach
  duties. Keep the data minimal: email, display name, the user's own rows. No tracking of what
  signed-in users calculate. R7 puts customer workbooks on our side, which is a different order of
  responsibility from anything else here; it is last for that reason.
- *Clean room.* R2 is an intake of facts from strangers. A contributor may paste Microsoft's help
  text, or describe Excel internals they learned from a debugger or a disassembly. Contributor
  terms must say: your own words, observations made through Excel's public interface, no
  Microsoft text beyond a function's name and arguments. A reviewer rejects anything that claims
  to know how Excel works inside. A contributed claim about a value enters the handbook only after
  our own capture reproduces it; the contribution is a lead, never a source.
- *Clean room, second point.* User workbooks (R5, R7, and paid uploads) never enter the corpus,
  the witness bank or a test fixture. A corpus file needs its provenance and licence record
  first (AGENTS.md); an upload has neither. State this in the terms as a promise.
- *Trademark.* R5 pages are user content on our domain. They must not look like Microsoft's or
  like ours-endorsed; a footer line and a report link cover it.
- *Support load.* Password and email problems are handled by Supabase's flows, not by us. R5 needs
  a takedown route from day one (phishing pages are the usual abuse of free publishing). Mitigate
  by serving published pages from a separate origin, with no scripts beyond ours.

**Order inside the tier.** R1 and R2 first: they are cheap, they store almost nothing, and they
serve the handbook, which is the part of the project people already find. Then R3 and R4. R6
arrives with the first paid service. R5 after M5 and M6 are usable. R7 last, and only if asked for.

## 6. Paid services

Each one is work or compute on the customer's behalf. None makes the engine do more than Excel,
and none is the only way to get its result (commitment 3 of section 3).

### 6.1 The candidates

**P1. Workbook reports.** The customer uploads an `.xlsx` or `.xlsm`, or calls from CI, and gets a
report as HTML and JSON:
- *Parity:* every formula cell recalculated and compared with the answer Excel saved in the file:
  matched, mismatched, refused, missing, as counts over all formula cells.
- *Portability:* per VBA procedure and per host (Windows, macOS, Linux, server, web), whether it
  runs, may stop or cannot run; dormant and unresolvable references; formulas that reach the host
  (`CELL`, `INFO`, `RTD`, `WEBSERVICE`).
- *Macro footprint:* what a macro can touch, in the Guarded capability vocabulary.

Pricing shape to test: a free monthly quota (R6), then packs of reports, then a monthly plan for
CI use. Cost to run: seconds of Linux CPU per workbook in a sandbox, storage until the report is
fetched. Built from: `dnacalc diff` (closed), `dnacalc portability` (dc-4hzu2, in progress),
dc-x8vql, dc-xy16l, dc-8svfs.1. New: the upload service, the report renderer, the purge.

**P2. Support and LTS plans, with the provenance dossier.** The decision of 2026-11-29. Three
levels to test:
- *Supported:* a named contact, a stated response time for defects, and fixes to Excel mismatches
  the customer reports taken ahead of the queue.
- *LTS:* a release line kept patched for a stated period, for the engine crates, the bindings, the
  runner and the desktop MSIs, with silent-install packaging for IT departments.
- *OEM:* for a company shipping the engine or CalcFunc inside its own product: the above, plus the
  provenance dossier (per-file origin, the licence ledger, the clean-room rules and how they were
  kept, the third-party notices) as a signed document they can hand to their own lawyers.

Pricing shape: annual, by invoice. Cost to run: our time, and the standing duty of an LTS line,
which conflicts with "master only" (see risks). Built from: dc-96l, dc-ysl.11, dc-fk66, dc-dfl.2.x.

**P3. Headless calculation API.** HTTPS endpoints to evaluate a formula, recalculate a workbook
with changed inputs, and read results, without Excel. Pricing shape: free quota, then by use
(calls or CPU-seconds), or a monthly plan with included use. Cost to run: a Linux worker pool with
a sandbox and hard limits per job, monitoring, and someone answering when it is down. Built from:
the runner and `calc-host`. New: the HTTP workers, the queue, metering.

**P4. VBA builds (CalcVBA).** A customer's VBA project built into a DLL, a Linux `.so`, an exe or
a COM server, with a report of what could not be carried. Sold as a per-build service or bundled
into P2. Cost: little compute, much engineering time on edge cases. Built from: `calcvba-cli
build`. Open: dc-8svfs.3 to .8, .16.

**P5. XLL rebuilds for Linux and macOS.** A customer's C or C++ XLL source recompiled against our
C API with the portable `xlcall` header, and tested against the Windows original's recorded
answers. Cost: build machines (a macOS one is a fixed cost), and much engineering time, because
real XLLs call Win32. Built from: dc-ljnou and dc-17spk.16 (closed). Open: dc-17spk.14, .17, .18,
.23.

**P6. Conformance kit for spreadsheet makers.** The witness bank packaged as a test suite another
engine can run against itself, with a scored report. The data is free (section 3); the paid part
is a private run, help reading the result, and new rows captured to order for the functions they
care about. Cost: Touchstone time on this PC for new rows, and our time. This fits the
quiet-presence aim (dc-xnske) and the handbook, and has no competitor we know of. It is listed
because the bead asked about Touchstone; see the risk on live Excel below before pursuing it.

**P7. Consulting.** Scoped migrations and audits. No software needed. Cost: the owner's hours.

**P8. Hosted add-ins and workbook apps for teams.** Deferred. It needs M6, Office.js hosting,
tenancy and access control, and it means running customers' code on our servers.

### 6.2 What we deliberately do not offer

- **No live Excel run for a customer.** Not as a parity check, not as an "ask Excel" API, not as a
  fallback. Microsoft does not support unattended server-side automation of Office and its licence
  does not cover serving unlicensed clients that way (the of1 draft quotes KB 257757 and the
  unattended RPA note). Touchstone stays an internal instrument on the owner's licensed desktop,
  producing recorded answers that we publish as facts. P6's "rows captured to order" is that same
  internal research, on functions we choose to cover, published to everyone; it is never a
  customer's workbook run through Excel. If that line cannot be held for P6, drop P6.
- **No paid tier of the apps.** No "pro" views, no paid VBA, no paid debugger. dc-ysl.7 listed
  these as candidates; they would break the calculating-is-never-gated rule and split the user
  base for little money.
- **No paid code.** Decided 2026-11-29.
- **No server-side execution of customers' native add-ins.** Running an uploaded XLL or COM DLL is
  running arbitrary machine code. Add-in testing stays a local tool (the desktop apps, the runner
  in the customer's CI).
- **No resale of user data, no advertising, no tracking.**

### 6.3 Comparison

| | Value to the customer | Ready | Cost to run | Support load | Verdict |
|---|---|---|---|---|---|
| P1 Reports | high for migration and audit; shows our honest counts | near: runner pieces in progress | low, per job | low if the report explains itself | **first** |
| P2 Support, LTS, dossier | high for companies embedding the engine | needs dc-96l, signed builds, a release line | time | this is the support load, priced | **second**, by invoice |
| P3 API | high for developers who cannot run Excel on a server | runner exists; service does not | medium, standing | medium; outages are ours | **third** |
| P4 VBA builds | high for a few | compiler exists; edge cases open | low compute, high time | high | later, inside P2 or P7 first |
| P5 XLL rebuilds | high for a few | dispatcher closed; ABI work open | medium, macOS fixed cost | high | later, as consulting first |
| P6 Conformance kit | medium, niche, strategic | bank exists; packaging does not | low | low | opportunistic |
| P7 Consulting | high per customer | now | owner's hours | n/a | opportunistic, capped |
| P8 Team hosting | unknown | far | high | high | deferred |

### 6.4 Risks common to the paid tier

- *Privacy and confidentiality.* A financial model is often the most sensitive file a company
  has. For P1 and P3: uploads go to a named service after an explicit action; the default is to
  delete the workbook when the job ends and the report when it is fetched or after a short stated
  period; nothing from an upload is logged beyond counts and timings; nothing enters a corpus.
  Larger customers will ask for a data processing agreement and a region; have an answer before
  the first sale. The free runner is the answer for anyone who cannot upload at all, and saying so
  costs us nothing.
- *Untrusted files.* Zip bombs, huge ranges, endless iteration, hostile VBA. Every job runs in a
  sandbox (the Bubblewrap arrangement already used for corpus runs, per the of1 draft) with CPU,
  memory, time and VBA-step caps, no network, and a fresh file system. This is the main
  engineering risk of P1 and P3 and needs its own review before launch.
- *Clean room.* Customers and consultants must not hand us what we may not read: Microsoft source,
  disassembly, debugger traces of Excel, or files from inside an Office installation. P4, P5 and
  P7 engagements carry a clause saying so, and the engineer refuses such material. A customer's
  own XLL source is theirs to give; Microsoft's `xlcall.h` is not ours to redistribute, which is
  why dc-ljnou wrote a portable header of our own.
- *Trademark.* Report and plan names, section 8. The parity report must say on its first line
  what it compares with: "the answers Excel saved in this file", never "verified by Excel" or
  "Excel-certified".
- *Over-claiming.* A paid report inherits the honesty rules: refused cells count as failures, a
  cached value is never shown as calculated, and static VBA analysis says "unknown" where it
  cannot tell. A report that flatters is worth less than none.
- *Support load.* P2 is the only place a response time is promised. P1 and P3 are self-serve with
  documentation and a status page; a paying customer gets a contact address, not a response time,
  unless they also hold a P2 plan. Cap consulting hours (question 8).
- *LTS against "master only".* AGENTS.md forbids branches, and `RELEASES.md` cuts every patch from
  master. A true LTS line needs either a branch, which needs an owner ruling, or a definition of
  LTS as "the newest release, with a promise of no regressions on your recorded workbooks". The
  second is cheaper and fits how the project already measures itself (question 7).
- *Money handling.* Stripe Managed Payments (Stripe as merchant of record, handling sales tax) is
  the stated preference where eligible; the of1 draft notes it excludes consulting and human
  support. So P1 and P3 go through Checkout, and P2 and P7 by ordinary invoice. Eligibility
  depends on the legal entity and country (question 2).

## 7. Order to build it in

Each step is useful if the next never happens.

| Step | What | Depends on | New beads to file after the owner's read |
|---|---|---|---|
| 1 | **Words first.** A privacy page, a terms page, the three commitments of section 3 on the licence page, and the trademark wording of section 8 applied across `docs/site/pages`. No accounts yet. | owner's approval of the wording | site wording pass; privacy and terms pages |
| 2 | **Accounts, minimal.** dc-ysl.7's Supabase project with login only, on its own origin, and features R1 (fix notices) and R2 (contributions with review). No Stripe yet. | step 1; question 5; owner sets up the project and keys | account shell module; contributions queue and contributor terms; fix-notice mailer |
| 3 | **Workbook reports as a local product.** Finish dc-4hzu2, dc-x8vql, dc-xy16l, dc-8svfs.1 and give the runner one HTML report (`dnacalc report`). Free, local, and the exact thing the paid service will run. | those beads | `dnacalc report` renderer |
| 4 | **Workbook reports hosted (P1), free quota only.** Upload, sandboxed job, report, purge. Registered users, no payment. This proves the sandbox and the retention promise under real files before money is involved. | steps 2 and 3; question 4; a security review of the sandbox | upload and job service; sandbox review; purge and its test |
| 5 | **Stripe, for report packs.** dc-ysl.7's ledger, Checkout and webhook. The first money. | step 4; questions 1 and 2; owner sets up Stripe | entitlement ledger and Checkout |
| 6 | **Support and LTS plans (P2), by invoice.** Needs signed installers (dc-fk66.2, .3), release streams (dc-ysl.11), the dossier (dc-96l) and at least one published binding (dc-dfl.2.x). Can be sold to a first customer by conversation before the page exists. | those beads; question 7 | plan terms; dossier document |
| 7 | **Calculation API (P3).** Reuses the job service of step 4 and the billing of step 5. | steps 4 and 5 | HTTP API, metering |
| 8 | **Saved sessions and settings (R3, R4), published links (R5).** | step 2; M5 and M6 for R5 | session sync; page publishing with takedown |
| 9 | **VBA and XLL build services (P4, P5).** Sold as consulting until three engagements show what repeats. | dc-8svfs.x, dc-17spk.x | none yet |

Steps 1 to 3 need no payment provider and little risk, and step 3 is worth doing even if nothing
is ever sold. Consulting (P7) and the conformance kit (P6) are not steps: take them when someone
asks, within the cap.

**Checks before deciding** (not done for this paper): Supabase and Stripe current plan and fee
lists; Managed Payments eligibility for the owner's entity; the price of a code-signing
certificate; a lawyer's read of the trademark wording and of the terms and privacy pages.

## 8. Wording about Excel, for every tier

The licence page already carries the right line: "Microsoft and Excel are trademarks of Microsoft
Corporation. DNA Calc is an independent project." The rest of the wording should follow one short
rule set. This is a working draft for a lawyer's read (question 9), not legal advice.

- **Use "Excel" to say what we work with, never as part of a name of ours.** "Opens Excel
  workbooks", "matches Excel's answers on 78,162 of 78,296 formula cells (date, commit)", "for
  Excel add-ins". Not "DNA Excel", "Excel Cloud", an "Excel plan", or a domain or package name
  containing "excel". Package names: `calcfunc`, `dnacalc`.
- **"Excel-compatible" with evidence beside it.** The README and site already use the word. Keep
  it, and never use "100% compatible", "identical", "drop-in replacement", "certified" or
  "official". A count with a date is both more honest and safer.
- **No Microsoft logos, icons, screenshots of Excel, or product artwork** anywhere, including
  reports and published pages. Already the rule for the apps (`CLEAN_ROOM.md`).
- **The disclaimer on every site footer, every report and every installer's About box**, not only
  the licence page.
- **"Handbook of Excel Functions"** is a descriptive title for a reference work, with attributed
  one-line quotations of Microsoft's descriptions. It is the name most exposed to a complaint
  because "Excel" is in a title. Recommended: keep it, carry the disclaimer on every page, and put
  it first in the lawyer's read.
- **Paid names say what the thing does:** "Workbook parity report", "Portability report",
  "Calculation API", "Supported", "LTS", "OEM". None contains "Excel".
- **"Touchstone" stays an internal name** in public copy about services. Public articles may
  describe how we record Excel's answers; no service page should suggest customers get access to
  an Excel we run.

## 9. Open questions for the owner, with a recommendation each

1. **Which paid service first?**
   *Recommend:* workbook reports (P1), reached through steps 3 and 4 so that the free local report
   and a free hosted quota exist before any charge. It is nearest to ready, cheapest to run, and
   shows the project's honest counts to exactly the people deciding whether to trust the engine.

2. **Which legal entity and country hold the Stripe account, and is Managed Payments available?**
   *Recommend:* DNA Kode, Inc. (the copyright holder in the licence) unless there is a tax reason
   otherwise; use Managed Payments for P1 and P3 if eligible, and ordinary invoices for P2 and P7.
   If it is not eligible, start with P2 by invoice and delay self-serve payment.

3. **Are signed installers free?**
   *Recommend:* yes, always. An unsigned build that trips SmartScreen costs adoption, and charging
   for the signature would gate running the app. Companies pay for LTS, silent-install packaging
   and support (P2), not for the signature.

4. **How long do we keep an uploaded workbook?**
   *Recommend:* not at all in the first version. Delete the workbook when the job ends; keep the
   report for seven days or until deleted by the user; keep counts and timings only in logs.
   Opt-in storage (R7) only later and only if customers ask.

5. **Where do accounts live, so the anonymous apps keep `connect-src 'self'`?**
   *Recommend:* the web apps stay exactly as they are at dnacalc.com and onecalc.dnacalc.com with
   the strict CSP. Accounts, reports and the API live on their own origins (for example
   `account.dnacalc.com` and `api.dnacalc.com`), and published user pages on a third that shares
   no cookies with either. The app links out to the account site; it does not embed it. A
   signed-in sync feature inside the app (R3, R4) then needs one narrowly widened `connect-src`,
   which should be a separate build of the page or an explicit owner decision at step 8, not
   something step 2 slips in.

6. **Does a free account get API and report quota, or is the quota a trial that ends?**
   *Recommend:* a standing small monthly quota, not a trial. It costs little at the sizes proposed
   (a few reports, on the order of a thousand formula calls), it keeps students and add-in authors
   with us, and limits per account plus the sandbox caps bound the abuse. Set the numbers after
   step 4 has measured the real cost per job.

7. **What does "LTS" mean under master-only?**
   *Recommend:* define it without a branch: a named release that stays downloadable for a stated
   period, plus a promise that each later release is checked against the customer's own recorded
   workbooks (their parity reports must not get worse) before they are asked to move. Patches are
   new releases from master, as `RELEASES.md` already says. Offer back-ported fixes on a branch
   only if a paying customer requires it, and take that ruling then.

8. **How much consulting, while the product is being built?**
   *Recommend:* a fixed cap the owner chooses (the of1 draft asked the same), fixed-fee discovery
   audits first, and a rule that an engagement must produce a general fix or a general report
   feature, never a customer-only fork or a function Excel does not have.

9. **Who reads the wording before money is taken?**
   *Recommend:* one lawyer's review, before step 5, of the trademark wording in section 8 (the
   handbook title first), the terms, the privacy notice and the contributor terms. Steps 1 to 4
   can proceed on the draft wording because nothing is sold.

10. **Is the conformance kit (P6) wanted at all?**
    *Recommend:* yes as free data and a published how-to, which serves dc-xnske; paid help only on
    request. Do not build a hosted product for it, and never let it become a way to ask our Excel
    a customer's questions.

11. **Should the three commitments of section 3 be published?**
    *Recommend:* yes, on the licence page, in the owner's words. They cost nothing we have not
    already decided, and they are what lets a company build on the engine without asking us.

## 10. What this paper did not do

- It set no prices. The shapes (quota, pack, monthly, annual by invoice) are to test with the
  first customers.
- It checked no supplier's current fees or eligibility rules, and did no legal review.
- It measured no cost per report or per API call; step 4 is where that is measured.
- It filed no beads. The new ones named in section 7 wait on the owner's answers, as the of1
  draft's did.
