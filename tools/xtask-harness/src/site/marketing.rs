//! The public site pages, built from the checked-in copy, evidence and app bundles.

use super::content::{TABLE_ALIGNMENT, escape, markdown, render_markdown, resolve_markdown};
use super::llms::{self, Index, Section};
use super::{CONTENT_HOST, app_page, blog, downloads, files_under, read, write_nested};
use crate::app::{bind_web_entry, web_bindgen};
use crate::cargo::{self, Workspace};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

const FUN: &str = "docs/fun";
const NUMBER_TEXT_ROUTE: &str = "/articles/last-bit-number-text/";
const IRR_TRANSCRIPT_DIR: &str = "docs/articles/last-bit-irr-transcript";
const IRR_TRANSCRIPT_ROUTE: &str = "/articles/last-bit-irr-transcript/";
const IRR_TRANSCRIPT_TITLE: &str = "The last bit: cb25 IRR research transcript";
const IRR_TRANSCRIPT_ASSETS: &[&str] = &[
    "viewer.css",
    "viewer.js",
    "overlay.js",
    "data.json",
    "review.json",
];
const ARTICLES: &[(&str, &str, Section, &str)] = &[
    (
        "last-bit-normsinv.md",
        "/articles/last-bit-normsinv/",
        Section::Evidence,
        "How measured tail values reproduce Excel's inverse normal distribution.",
    ),
    (
        "last-bit-gamma.md",
        "/articles/last-bit-gamma/",
        Section::Evidence,
        "Excel measurements and arithmetic behind the gamma family.",
    ),
    (
        "last-bit-beta.md",
        "/articles/last-bit-beta/",
        Section::Evidence,
        "How the 29 incomplete-beta callers moved across AS 109, Ext80 bgrat and Modified-Lentz bfrac.",
    ),
    (
        "last-bit-pmt.md",
        "/articles/last-bit-pmt/",
        Section::Evidence,
        "How the five PMT and amortization functions reached 100% exact on 308,710 witness rows.",
    ),
    (
        "last-bit-bessel.md",
        "/articles/last-bit-bessel/",
        Section::Evidence,
        "The rounding of large-argument Bessel approximations and backward recurrence.",
    ),
    (
        "last-bit-linest.md",
        "/articles/last-bit-linest/",
        Section::Evidence,
        "The rounding and summation order behind Excel's regression and prediction results.",
    ),
    (
        "last-bit-number-text.md",
        NUMBER_TEXT_ROUTE,
        Section::Evidence,
        "Excel's 15-digit text conversion and the evidence behind it.",
    ),
    (
        "last-bit-status.md",
        "/articles/last-bit-status/",
        Section::Evidence,
        "Witness results for the numerical families covered in the last-bit articles.",
    ),
    (
        "calcvba-variant.md",
        "/articles/calcvba-variant/",
        Section::Developers,
        "How CalcVBA represents Automation values and preserves COM identity.",
    ),
];
const VIDEO: &[(&str, &str)] = &[
    ("README.md", "/blog/video/"),
    ("SERIES_PLAN.md", "/blog/video/series-plan/"),
    (
        "01-dna-calc-on-windows.md",
        "/blog/video/01-dna-calc-on-windows/",
    ),
    (
        "02-formula-explorer-addin-bench.md",
        "/blog/video/02-formula-explorer-addin-bench/",
    ),
    (
        "03-how-we-match-excel.md",
        "/blog/video/03-how-we-match-excel/",
    ),
];
const PAGES: &str = "docs/site/pages";
/// The page about the libraries, and the version of the published release `libraries-v<version>` that it links to.
const LIBRARIES: &str = "docs/site/developers/libraries.md";
const LIBRARIES_RELEASE: &str = "0.3.1";
const LAYOUT: &str = "docs/site/layout.json";
const WITNESS: &str = "crates/calc-func/witness-status.tsv";
const FUZZ_STATUS: &str = crate::fuzz::smart::table::PATH;
/// The guides for people who use DNA Calc: the file in docs/user, its route and its line in the site's index.
/// The files link to each other by name, and the site turns those links into routes.
const HELP: &[(&str, &str, &str)] = &[
    (
        "README.md",
        "/help/",
        "What DNA Calc has that Excel does not, or does otherwise, one short paragraph each.",
    ),
    (
        "views.md",
        "/help/views/",
        "Which view for what: Board, Notebook, Model map, What-if and Apps, when each helps or not, and how to set it up.",
    ),
    (
        "board.md",
        "/help/board/",
        "The Board: a list as cards in lanes, from any kind of list, with sums and targets of the workbook; also how an agent makes one.",
    ),
    (
        "macros.md",
        "/help/macros/",
        "Macro security: what the levels Off, Guarded and Unguarded allow, and how to choose one.",
    ),
    (
        "add-ins.md",
        "/help/add-ins/",
        "Which kinds of Excel add-in load on Windows, on Linux and in the browser, and what can be built again.",
    ),
    (
        "compatibility.md",
        "/help/compatibility/",
        "Where DNA Calc differs from Excel: missing functions and fonts, regions, and what you can choose.",
    ),
    (
        "steady-answers.md",
        "/help/steady-answers/",
        "Where Excel's answer depends on chance or on what it calculated before, and what DNA Calc gives, with examples.",
    ),
    (
        "workshop.md",
        "/help/workshop/",
        "The Workshop: choose the editor you write macros, scripts and add-ins in, and what it leaves alone.",
    ),
    (
        "your-own-agent.md",
        "/help/your-own-agent/",
        "Let your own AI agent into an open workbook, where it proposes changes that you accept or dismiss.",
    ),
    (
        "agents.md",
        "/help/agents/",
        "Start here if you are an AI agent: workbooks, macros, debugging, views, function reference and libraries, and which tool does what.",
    ),
    (
        "classic-grid.md",
        "/help/classic-grid/",
        "Look up grid controls, keyboard shortcuts, Paste Special and Flash Fill.",
    ),
];

/// The test portfolio's committed data (docs/design/function-test-portfolio.md, section 6).
const CANARIES: &str = "crates/calc-func/tests/canaries";
const CLASS_STATUS: &str = "crates/calc-func/class-status.tsv";
const BATCH_STATUS: &str = "crates/calc-func/batch-status.tsv";
/// Hard x87 on the Ryzen that runs Excel: the class whose counts the page shows (design section 7).
const REFERENCE_CLASS: &str = "hard/AMD-23-96";
const RELEASES: &str = "docs/plan/RELEASES.md";
const VBA: &str = "crates/calc-vba/tests/corpus/baseline.json";
const SAMPLE: &str = "crates/calc-doc/tests/fixtures/cdoc_m1_2/d1.xlsx";

const NAV: &[(&str, &str)] = &[
    ("/", "Home"),
    ("/views/", "Views"),
    ("/automation/", "Automation"),
    ("/engine/", "Engine"),
    ("/platforms/", "Platforms"),
    ("/onecalc/", "Formula Explorer"),
    ("/developers/", "Developers"),
    ("/handbook/", "Handbook"),
    ("/blog/", "Blog"),
    ("/help/", "Help"),
    ("/download/", "Download"),
];

type Page = (
    &'static str,
    &'static str,
    &'static str,
    Option<(Section, &'static str)>,
);

const PAGES_BY_ROUTE: &[Page] = &[
    ("", "home", "Excel workbooks, without Excel", None),
    (
        "views/",
        "views",
        "One workbook, several views",
        Some((
            Section::Products,
            "What each view is for: the grid, the Board, the Notebook and the Model map, and the Apps, panels and Formula Explorer beside them.",
        )),
    ),
    (
        "automation/",
        "automation",
        "Automation",
        Some((
            Section::Products,
            "Run a workbook's macros, decide how much they may do, and see which Excel add-ins load where.",
        )),
    ),
    (
        "engine/",
        "calculation",
        "Engine",
        Some((
            Section::Products,
            "How results are measured against Excel, and how to recalculate a workbook from a script or from Rust.",
        )),
    ),
    (
        "platforms/",
        "platforms",
        "Platforms",
        Some((
            Section::Products,
            "What the browser, Linux and Windows hosts can each open, run and load.",
        )),
    ),
    (
        "agents/",
        "agents",
        "Agents",
        Some((
            Section::Products,
            "What an agent can read, run and check today, and the proposal and skin lanes that are designed.",
        )),
    ),
    (
        "desktop/",
        "desktop",
        "DNA Calc for Windows",
        Some((
            Section::Products,
            "Open Excel workbooks and use the Windows hosts for native add-ins and VBA.",
        )),
    ),
    (
        "onecalc/",
        "onecalc",
        "DNA Calc - Formula Explorer",
        Some((
            Section::Products,
            "Type one Excel formula; see the answer, each step and the functions it uses, in the browser.",
        )),
    ),
    (
        "web/",
        "web",
        "In the browser",
        Some((
            Section::Products,
            "Open, calculate and edit Excel workbooks in the browser, without sending them anywhere.",
        )),
    ),
    (
        "developers/",
        "developers",
        "Developers",
        Some((
            Section::Developers,
            "Choose a workbook, formula, VBA or add-in integration.",
        )),
    ),
    (
        "developers/addins/",
        "addins",
        "Add-ins",
        Some((
            Section::Developers,
            "Run the pinned Windows x64 XLL bench example in Formula Explorer.",
        )),
    ),
    (
        "developers/vba/",
        "vba",
        "VBA",
        Some((
            Section::Developers,
            "Use the experimental VBA host and read its measured coverage by project and route.",
        )),
    ),
    (
        "developers/engine/",
        "engine",
        "Engine and runner",
        Some((
            Section::Developers,
            "Round-trip a workbook with the Linux runner or the Rust workbook doctest.",
        )),
    ),
    (
        "handbook/",
        "handbook",
        "Handbook of Excel Functions",
        Some((
            Section::Handbook,
            "Search the Handbook from the product site.",
        )),
    ),
    ("play/", "play", "Playground", None),
    ("daily/", "daily", "What does Excel say?", None),
    (
        "download/",
        "download",
        "Download",
        Some((
            Section::Products,
            "Download DNA Calc for Windows and Linux.",
        )),
    ),
    ("about/", "about", "About", None),
    ("licence/", "licence", "Licence", None),
    (
        "status/",
        "status",
        "Status",
        Some((
            Section::Evidence,
            "Read dated workbook and Function Bank results with their denominators and build references.",
        )),
    ),
];

#[derive(Deserialize)]
struct Settings {
    browser_app_url: String,
}

pub(super) struct Layout<'a> {
    prefix: &'a str,
    explorer: &'a str,
}

impl Layout<'_> {
    pub(super) fn page(&self, route: &str, title: &str, extra: &str, contents: &str) -> String {
        let mut links = String::new();
        for &(href, label) in NAV {
            let active = href == route || (href != "/" && route.starts_with(href));
            let current = if active {
                r#" aria-current="page""#
            } else {
                ""
            };
            let _ = write!(links, r#"<a href="{href}"{current}>{label}</a>"#);
        }
        let title = escape(title);
        let prefix = self.prefix;
        let discovery = llms::DESCRIBED_BY;
        let explorer = if contents.contains("data-onecalc-box") {
            // The box loads the engine on first focus (box.js); the page loads only that script.
            format!(r#"<script src="{prefix}/box.js" defer></script>"#)
        } else if contents.contains(r#"id="onecalc""#) {
            format!(
                r#"<link rel="stylesheet" href="{prefix}/explorer/app.css"><script type="module" src="{prefix}/explorer/boot.js"></script>"#
            )
        } else {
            String::new()
        };
        let standalone = if route == "/onecalc/" {
            " data-onecalc-standalone"
        } else {
            ""
        };
        let home = if route == "/" { " site-home" } else { "" };
        let logo = logo();
        // The Explorer's page skips straight to the formula (fxi1 pick 22).
        let skip = if route == "/onecalc/" {
            r##"<a class="site-skip" href="#formula">Skip to the formula</a>"##
        } else {
            r##"<a class="site-skip" href="#main">Skip to content</a>"##
        };
        format!(
            r##"<!doctype html>
<html lang="en" data-dna-theme="cockpit-dark">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} | DNA Calc</title>
<link rel="icon" href="{prefix}/favicon.ico">
{explorer}<link rel="stylesheet" href="{prefix}/site.css">{discovery}{extra}
</head>
<body class="site{home}"{standalone}>
{skip}
<header class="site-header"><div class="site-bar">
<a class="site-brand" href="/" aria-label="DNA Calc">{logo}</a>
<nav class="site-nav" aria-label="Main navigation">{links}</nav>
</div></header>
<main class="site-main" id="main">{contents}</main>
<footer class="site-footer"><div class="site-footer-inner"><span>DNA Calc · Excel workbooks, without Excel</span>
<a href="/desktop/">Windows</a><a href="/web/">Browser</a><a href="/play/">Playground</a><a href="/about/">About</a><a href="/licence/">Licence</a><a href="/status/">Status</a><a href="/build.json">Build record</a><a href="/agents/">For agents</a>
</div></footer>
</body>
</html>
"##
        )
    }
}

/// The sign and the name as drawings in the page (STRAND.md 4.2). The link around them carries the name as text.
fn logo() -> String {
    let sign = dna_strand::SIGN_SVG;
    // The master's note and title are for who edits it.
    let (open, rest) = sign.split_once("<!--").expect("the sign has a note");
    let blocks = rest.split_once("</title>").expect("the sign has a title").1;
    format!("{open}{blocks}{}", dna_strand::NAME_SVG).replace("<svg ", r#"<svg aria-hidden="true" "#)
}

pub(super) fn stage_assets(ws: &Workspace, staging: &Path) -> Result<(), String> {
    let root = &ws.root;
    write_nested(
        &staging.join("favicon.ico"),
        &read(&root.join("apps/dna-calc-preview/web/icons/favicon.ico"))?,
    )?;
    let mut css = dna_strand::stylesheet();
    css.push_str(&source(root, "docs/site/site.css")?);
    css.push_str(TABLE_ALIGNMENT);
    write_nested(&staging.join("site.css"), css.as_bytes())?;
    write_nested(
        &staging.join("handbook.js"),
        &read(&root.join("docs/site/handbook.js"))?,
    )?;
    write_nested(
        &staging.join("daily.js"),
        &read(&root.join("docs/site/daily.js"))?,
    )?;
    write_nested(
        &staging.join("box.js"),
        &read(&root.join("docs/site/box.js"))?,
    )?;
    for name in fun_files(root)? {
        if name.ends_with(".css") || name.ends_with(".js") {
            write_nested(
                &staging.join("fun").join(&name),
                &read(&root.join(FUN).join(name))?,
            )?;
        }
    }
    println!("SITE CONTENT building CalcFunc's number-to-text explorer");
    bind_web_entry(
        ws,
        &web_bindgen()?,
        "calc-func",
        ["--example", "number-text-wasm"],
        &[],
        &staging.join("fun"),
    )
}

pub(super) fn build(
    ws: &Workspace,
    output: &Path,
    prefix: &str,
    calc: &str,
    explorer: &str,
    commit: &str,
    version: &str,
    built: &str,
    include_drafts: bool,
) -> Result<(), String> {
    let root = &ws.root;
    let settings: Settings =
        serde_json::from_str(&source(root, LAYOUT)?).map_err(|e| format!("{LAYOUT}: {e}"))?;
    if !matches!(
        settings.browser_app_url.as_str(),
        "/app/" | "https://app.dnacalc.com/" | "https://dnacalc.com/"
    ) {
        return Err(format!(
            "{LAYOUT}: browser_app_url must be /app/, https://app.dnacalc.com/ or https://dnacalc.com/"
        ));
    }
    let url = escape(&settings.browser_app_url);
    let app_address = if include_drafts {
        format!(r#"<p class="site-note">Configured public app address <code>{url}</code></p>"#)
    } else {
        format!(r#"<p><a href="{url}">Open the public browser app</a></p>"#)
    };
    let layout = Layout { prefix, explorer };
    let corpus = corpus_counts(root)?;
    let (bank_counts, bank_functions, bank_clean) = bank_counts(root)?;
    let bank_clean = format!(
        "{} of the {} functions in the bank match on every row.",
        number(bank_clean),
        number(bank_functions)
    );
    let workbook = metric(
        "Workbook corpus",
        corpus.matched,
        corpus.total,
        &corpus.evidence,
    )?;
    let bank = metric(
        "Function bank",
        bank_counts.matched,
        bank_counts.total,
        &bank_counts.evidence,
    )?;
    let metrics = format!(r#"<div class="site-metrics">{workbook}{bank}</div>"#);
    let cards = build_fun(root, output, prefix)?;
    let mut index = Index::default();
    let vba = vba_table(root)?;
    let fuzz = fuzz_section(root)?;
    let portfolio = portfolio_section(root)?;
    let builds = builds_table(version, commit, built);
    let runner = runner_commands(root)?;
    let live = live_box(layout.explorer)?;
    let small = formula_box(prefix);
    let daily_data = daily_data(root)?;
    let windows_files = downloads::windows_files();
    let linux_files = downloads::linux_files();

    for &(route, filename, title, discovery) in PAGES_BY_ROUTE {
        let mut contents = source(root, &format!("{PAGES}/{filename}.html"))?;
        for (key, value) in [
            ("live", live.as_str()),
            ("live:box", small.as_str()),
            ("metrics", &metrics),
            ("bank_clean", &bank_clean),
            ("bank", &bank),
            ("cards", &cards),
            ("vba", &vba),
            ("fuzz", &fuzz),
            ("portfolio", &portfolio),
            ("builds", &builds),
            ("runner", &runner),
            ("windows_files", &windows_files),
            ("linux_files", &linux_files),
            ("daily_data", &daily_data),
            ("app_address", &app_address),
            ("macro_levels", &macro_levels()),
        ] {
            contents = contents.replace(&format!("{{{{{key}}}}}"), value);
        }
        contents = explore_links(contents).map_err(|e| format!("{filename}: {e}"))?;
        if contents.contains("{{") {
            return Err(format!("{filename}: unresolved site placeholder"));
        }
        let extra = if filename == "handbook" {
            format!(r#"<script src="{prefix}/handbook.js" defer></script>"#)
        } else if filename == "daily" {
            format!(r#"<script src="{prefix}/daily.js" defer></script>"#)
        } else {
            String::new()
        };
        let route_url = format!("/{route}");
        if let Some((section, description)) = discovery {
            index.add(section, title, &route_url, description);
        }
        let page = layout.page(&route_url, title, &extra, &contents);
        write_nested(&output.join(format!("{route}index.html")), page.as_bytes())?;
    }
    write_nested(
        &output.join("app/index.html"),
        with_site_metadata(
            app_page(calc.to_owned(), &format!("{prefix}/calc"))?,
            prefix,
        )
        .as_bytes(),
    )?;
    write_nested(&output.join("sample.xlsx"), &read(&root.join(SAMPLE))?)?;
    for (section, label, url, description) in [
        (
            Section::Developers,
            "Skill for agents",
            "/SKILL.md",
            "Start here if you are an AI agent: what DNA Calc is, which tool does what, and where a request belongs.",
        ),
        (
            Section::Developers,
            "Formula links",
            "/developers/calcfunc/#links",
            "Open any formula with #f=; inputs and settings travel after the # and are never sent to a server.",
        ),
        (
            Section::Products,
            "What does Excel say? (daily puzzle)",
            "/daily/",
            "One Excel formula puzzle a day, with Excel's recorded answer and the reason.",
        ),
        (
            Section::Products,
            "Formula Gallery",
            "/onecalc/gallery/",
            "Formulas to notice, change and observe, by room, with Excel's recorded answers; the Hall of Shame is one room.",
        ),
        (
            Section::Handbook,
            "Handbook llms.txt",
            "https://handbook.dnacalc.com/llms.txt",
            "Discover the Handbook's reference and structured records.",
        ),
        (
            Section::Handbook,
            "Handbook catalogue",
            "https://handbook.dnacalc.com/catalogue/index.html",
            "Browse Excel functions, operators and aliases.",
        ),
        (
            Section::Handbook,
            "ROUND example",
            "https://handbook.dnacalc.com/functions/ROUND.html",
            "Read behaviour, quirks, examples and available evidence for ROUND.",
        ),
        (
            Section::Handbook,
            "ROUND JSON",
            "https://handbook.dnacalc.com/api/functions/FUNC.ROUND.json",
            "Get the matching structured record and its sources.",
        ),
        (
            Section::Handbook,
            "Handbook function notes",
            "https://handbook.dnacalc.com/notes/index.html",
            "Read recorded Excel quirks, their scope and reproductions.",
        ),
        (
            Section::Handbook,
            "Handbook notes JSON",
            "https://handbook.dnacalc.com/api/notes.json",
            "Get the related machine-readable note records.",
        ),
        (
            Section::Handbook,
            "Handbook ID index",
            "https://handbook.dnacalc.com/api/index.json",
            "Resolve function, operator and alias IDs to canonical records.",
        ),
        (
            Section::Evidence,
            "Build record",
            "/build.json",
            "Inspect this site's source revision, build time and file hashes.",
        ),
        (
            Section::Evidence,
            "Function Bank preview",
            "/fun/function-bank.html",
            "Explore measured Excel answers and bit-level comparisons.",
        ),
    ] {
        index.add(section, label, url, description);
    }
    build_guides(root, output, &layout, include_drafts, &mut index)?;
    build_explorer_pages(root, output, &layout, commit, &mut index)?;
    let posts = blog::build(
        root,
        output,
        CONTENT_HOST,
        include_drafts,
        Some((&layout, &mut index)),
    )?;
    index.write(output)?;
    llms::write_skill(output, &source(root, llms::SKILL_SOURCE)?)?;
    println!(
        "SITE CONTENT {} pages, {posts} blog posts",
        PAGES_BY_ROUTE.len()
    );
    Ok(())
}

/// Writes a Markdown page of ours with its Markdown edition. `## Title {#id}` gives a section a stable anchor (the
/// renderer escapes raw HTML): the marker leaves both editions, and the HTML heading gets the id.
fn write_anchored(
    output: &Path,
    layout: &Layout<'_>,
    file: &str,
    route: &str,
    page: &str,
    finish: impl FnOnce(String) -> String,
) -> Result<(), String> {
    if page.contains("{{") {
        return Err(format!("{file}: unresolved placeholder"));
    }
    let title = page
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("# "))
        .ok_or_else(|| format!("{file} has no title"))?;
    let mut anchors = Vec::new();
    let plain = page
        .lines()
        .map(|line| {
            let level = line.bytes().take_while(|&byte| byte == b'#').count();
            let marked = line.strip_suffix('}').and_then(|line| line.rsplit_once(" {#"));
            match marked {
                Some((heading, id)) if level > 1 && heading[level..].starts_with(' ') => {
                    anchors.push((level, heading[level + 1..].to_owned(), id.to_owned()));
                    heading
                }
                _ => line,
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let route = route.trim_matches('/');
    let extra = llms::write_edition(output, &format!("/{route}/index.md"), &plain)?;
    let mut html = markdown(&plain);
    for (level, title, id) in &anchors {
        let title = escape(title);
        let heading = format!("<h{level}>{title}</h{level}>");
        if !html.contains(&heading) {
            return Err(format!("{file}: heading {title:?} not rendered"));
        }
        html = html.replacen(&heading, &format!(r#"<h{level} id="{id}">{title}</h{level}>"#), 1);
    }
    let body = format!(r#"<article class="site-doc">{}</article>"#, finish(html));
    write_nested(
        &output.join(route).join("index.html"),
        layout.page(&format!("/{route}/"), title, &extra, &body).as_bytes(),
    )
}

/// The pages around the Formula Explorer (fxi1 picks 16, 17): the CalcFunc page with its Markdown
/// edition, and the gallery's rooms, generated from `docs/fun/formula-gallery.json`.
fn build_explorer_pages(
    root: &Path,
    output: &Path,
    layout: &Layout<'_>,
    commit: &str,
    index: &mut Index,
) -> Result<(), String> {
    // The CalcFunc page shows the crate's own doctest, so the snippet is the code that ran.
    let lib = source(root, "crates/calc-func/src/lib.rs")?;
    let invoke = doctest_snippet(&lib).ok_or("crates/calc-func/src/lib.rs has no doctest")?;
    let short = commit.get(..12).unwrap_or(commit);
    let page = source(root, "docs/site/developers/calcfunc.md")?
        .replace("{{calcfunc_invoke}}", &invoke)
        .replace(
            "{{commit}}",
            &format!(
                "[`{short}`](https://github.com/DnaCalc/DnaCalc/blob/{commit}/crates/calc-func/src/lib.rs)"
            ),
        );
    // The example link is code in the Markdown edition and a working link on the page.
    let example = "https://dnacalc.com/onecalc/#f=%3DROUND%282.345%2C2%29";
    write_anchored(output, layout, "docs/site/developers/calcfunc.md", "/developers/calcfunc/", &page, |html| {
        html.replacen(
            &format!("<code>{example}</code>"),
            &format!(r#"<a href="{example}"><code>{example}</code></a>"#),
            1,
        )
    })?;
    index.add(
        Section::Developers,
        "CalcFunc",
        "/developers/calcfunc/",
        "Excel's functions in your code: formula links, the runner, and Rust from the repository.",
    );

    // `cargo xtask libraries` runs the examples of this page too.
    let release = format!("libraries-v{LIBRARIES_RELEASE}");
    let page = source(root, LIBRARIES)?
        .replace("{{version}}", LIBRARIES_RELEASE)
        .replace("{{download}}", &format!("https://github.com/DnaCalc/DnaCalc/releases/download/{release}"))
        .replace("{{release}}", &format!("https://github.com/DnaCalc/DnaCalc/releases/tag/{release}"))
        .replace("{{guide}}", &format!("https://github.com/DnaCalc/DnaCalc/blob/{release}/docs/guide/libraries"));
    write_anchored(output, layout, LIBRARIES, "/libraries/", &page, |html| html)?;
    index.add(
        Section::Developers,
        "Libraries",
        "/libraries/",
        "Excel's functions, formulas and workbooks in your own program: which library to use, downloads, and an example for C, Python, C#, PowerShell, JavaScript and VBA.",
    );

    let gallery: serde_json::Value = serde_json::from_str(&source(root, GALLERY)?)
        .map_err(|e| format!("{GALLERY}: {e}"))?;
    let categories = gallery["categories"]
        .as_array()
        .ok_or_else(|| format!("{GALLERY}: no categories"))?;
    let plates = gallery["plates"]
        .as_array()
        .ok_or_else(|| format!("{GALLERY}: no plates"))?;
    let mut rooms = String::from(
        r#"<article><h1>Formula Gallery</h1><p class="site-lede">Formulas to notice, change and observe. Each opens in the Formula Explorer, where DNA Calc calculates it beside the answer Excel recorded.</p></article><ul class="gallery-rooms">"#,
    );
    for category in categories {
        let id = text_field(category, "id")?;
        let title = text_field(category, "title")?;
        let blurb = text_field(category, "blurb")?;
        let in_room: Vec<&serde_json::Value> = plates
            .iter()
            .filter(|plate| plate["category"].as_str() == Some(id))
            .collect();
        let _ = write!(
            rooms,
            r#"<li><a class="site-card" href="/onecalc/gallery/{id}/"><b>{}</b><span>{}</span><span class="site-status">{} plates</span></a></li>"#,
            escape(title),
            escape(blurb),
            in_room.len()
        );
        let mut room = format!(
            r#"<article><p><a href="/onecalc/gallery/">Formula Gallery</a> · <a href="/onecalc/">Formula Explorer</a></p><h1>{}</h1><p class="site-lede">{}</p></article><ol class="gallery-plates">"#,
            escape(title),
            escape(blurb)
        );
        for plate in in_room {
            let plate_id = text_field(plate, "id")?;
            let formula = text_field(plate, "formula")?;
            let link = ExplorerLinkText::new(formula, plate_id);
            let (recorded, art) = recorded_answer(&plate["excel"]);
            let art = art
                .map(|lines| format!(r#"<pre class="gallery-art">{}</pre>"#, escape(&lines)))
                .unwrap_or_default();
            let _ = write!(
                room,
                r#"<li class="gallery-plate" id="{plate_id}" data-gallery-plate="{plate_id}"><h2>{}</h2><pre>{}</pre><dl><dt>Notice</dt><dd>{}</dd><dt>Change</dt><dd>{}</dd><dt>Observe</dt><dd>Excel recorded {}. Open it to see what DNA Calc calculates, and its steps.</dd></dl>{art}<p><a class="site-button" href="{}">Open in the Formula Explorer</a></p></li>"#,
                escape(text_field(plate, "title")?),
                escape(formula),
                escape(plate["placard"].as_str().unwrap_or_default()),
                escape(plate["try_changing"].as_str().unwrap_or_default()),
                recorded,
                escape(&link.0),
            );
        }
        room.push_str("</ol>");
        write_nested(
            &output.join(format!("onecalc/gallery/{id}/index.html")),
            layout
                .page(
                    &format!("/onecalc/gallery/{id}/"),
                    &format!("{title} | Formula Gallery"),
                    "",
                    &room,
                )
                .as_bytes(),
        )?;
    }
    rooms.push_str("</ul>");
    write_nested(
        &output.join("onecalc/gallery/index.html"),
        layout
            .page("/onecalc/gallery/", "Formula Gallery", "", &rooms)
            .as_bytes(),
    )?;
    Ok(())
}

const GALLERY: &str = "docs/fun/formula-gallery.json";

fn text_field<'a>(value: &'a serde_json::Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("{GALLERY}: a {key} is missing"))
}

/// A plate's Explorer link: `#f=<formula>&from=plate:<id>`, percent-encoded as the Explorer's
/// link grammar reads it (calc-skin `ExplorerLink`).
struct ExplorerLinkText(String);

impl ExplorerLinkText {
    fn new(formula: &str, plate: &str) -> Self {
        Self(format!(
            "/onecalc/#f={}&from=plate:{}",
            percent(formula),
            percent(plate)
        ))
    }
}

fn percent(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte))
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Excel's recorded answer as HTML, and an art plate's lines.
fn recorded_answer(excel: &serde_json::Value) -> (String, Option<String>) {
    if let Some(values) = excel["spill"]["values"].as_array() {
        let rows = values.len();
        let columns = values.first().and_then(|row| row.as_array()).map_or(0, Vec::len);
        let cell = |v: &serde_json::Value| match v {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let lines = values
            .iter()
            .map(|row| {
                row.as_array()
                    .map(|cells| cells.iter().map(cell).collect::<Vec<_>>().join("\t"))
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join("\n");
        return (
            format!("an array of {rows} rows and {columns} columns"),
            Some(lines),
        );
    }
    let shown = match excel["type"].as_str() {
        Some("error") => excel["code"].as_str().unwrap_or_default().to_owned(),
        Some("boolean") => if excel["value"].as_bool() == Some(true) { "TRUE" } else { "FALSE" }.to_owned(),
        Some("text") => format!("\"{}\"", excel["value"].as_str().unwrap_or_default()),
        _ => match excel["value"].as_f64() {
            Some(n) => format!("{n}"),
            None => excel["value"].to_string(),
        },
    };
    (format!("<code>{}</code>", escape(&shown)), None)
}

/// The first ```-fenced example in a crate's `//!` documentation, without the comment markers.
fn doctest_snippet(lib: &str) -> Option<String> {
    let docs: Vec<&str> = lib
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    let start = docs.iter().position(|line| line.starts_with("```"))?;
    let end = start + 1 + docs[start + 1..].iter().position(|line| line.starts_with("```"))?;
    Some(docs[start + 1..end].join("\n"))
}

fn source(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))
}

fn build_guides(
    root: &Path,
    output: &Path,
    layout: &Layout<'_>,
    include_drafts: bool,
    index: &mut Index,
) -> Result<(), String> {
    let write_doc = |route: &str, title: &str, content: &str, edition: Option<(&str, &str)>| {
        let body = format!(r#"<article class="site-doc">{content}</article>"#);
        let extra = if let Some((path, text)) = edition {
            llms::write_edition(output, path, text)?
        } else {
            String::new()
        };
        let page = layout.page(route, title, &extra, &body);
        write_nested(
            &output
                .join(route.trim_start_matches('/'))
                .join("index.html"),
            page.as_bytes(),
        )
    };
    index.add(
        Section::Evidence,
        "Technical articles",
        "/articles/",
        "Read investigations into Excel’s numerical behaviour and CalcVBA’s Automation layout.",
    );
    let mut articles = String::from("<h1>Technical articles</h1><ul>");
    for &(filename, route, section, description) in ARTICLES {
        let path = format!("docs/articles/{filename}");
        let (title, content) = markdown_doc(root, &path)?;
        let mut content = resolve_markdown(&content, |link| {
            if matches!(
                link,
                "last-bit-irr-transcript/" | "last-bit-irr-transcript/index.html"
            ) {
                return Some(IRR_TRANSCRIPT_ROUTE.to_owned());
            }
            ARTICLES
                .iter()
                .find(|&&(name, _, _, _)| name == link)
                .map(|&(_, route, _, _)| route.to_owned())
        })
        .map_err(|e| format!("{path}: {e}"))?;
        if route == NUMBER_TEXT_ROUTE {
            content.push_str("\n\n[Try the number-to-text explorer](/fun/number-text.html)\n");
        }
        let html = markdown(&content);
        let _ = write!(
            articles,
            r#"<li><a href="{route}">{}</a></li>"#,
            escape(&title)
        );
        if route == NUMBER_TEXT_ROUTE {
            let _ = write!(
                articles,
                r#"<li><a href="{IRR_TRANSCRIPT_ROUTE}">{}</a></li>"#,
                escape(IRR_TRANSCRIPT_TITLE)
            );
        }
        let body = format!(r#"<p><a href="/articles/">All technical articles</a></p>{html}"#);
        let edition = format!("{route}index.md");
        write_doc(route, &title, &body, Some((&edition, &content)))?;
        index.add(section, &title, &edition, description);
    }
    let transcript_out = output.join(IRR_TRANSCRIPT_ROUTE.trim_start_matches('/'));
    let transcript_src = root.join(IRR_TRANSCRIPT_DIR);
    let transcript_page = source(root, &format!("{IRR_TRANSCRIPT_DIR}/index.html"))?;
    write_nested(
        &transcript_out.join("index.html"),
        with_site_metadata(transcript_page, layout.prefix).as_bytes(),
    )?;
    for asset in IRR_TRANSCRIPT_ASSETS {
        write_nested(
            &transcript_out.join(asset),
            &read(&transcript_src.join(asset))?,
        )?;
    }
    index.add(
        Section::Evidence,
        IRR_TRANSCRIPT_TITLE,
        IRR_TRANSCRIPT_ROUTE,
        "Navigable transcript of the cb25 research session that found Excel's IRR exact solver, with phases, key moments, argument and review.",
    );
    articles.push_str("</ul>");
    write_doc("/articles/", "Technical articles", &articles, None)?;

    for &(filename, route, description) in HELP {
        let path = format!("docs/user/{filename}");
        let (title, guide) = markdown_doc(root, &path)?;
        let guide = resolve_markdown(&guide, |link| {
            let (name, place) = link.split_once('#').unwrap_or((link, ""));
            let route = HELP.iter().find(|(known, ..)| *known == name)?.1;
            Some(if place.is_empty() { route.to_owned() } else { format!("{route}#{place}") })
        })
        .map_err(|e| format!("{path}: {e}"))?;
        let html = with_heading_ids(&markdown(&guide));
        let body = if route == "/help/" { html } else { format!(r#"<p><a href="/help/">Help</a></p>{html}"#) };
        let edition = format!("{route}index.md");
        write_doc(route, &title, &body, Some((&edition, &guide)))?;
        index.add(Section::Products, &title, &edition, description);
    }

    if include_drafts {
        for &(filename, route) in VIDEO {
            let (title, content) = markdown_doc(root, &format!("docs/site/video/{filename}"))?;
            let html = render_markdown(&content, |link| {
                if let Some(post) = link.strip_prefix("../blog/") {
                    return Some(match post.strip_suffix(".md") {
                        Some(stem) => format!("/blog/{stem}.html"),
                        None => "/blog/".to_owned(),
                    });
                }
                VIDEO
                    .iter()
                    .find(|&&(name, _)| name == link)
                    .map(|&(_, route)| route.to_owned())
            });
            let body = if filename == "README.md" {
                html
            } else {
                format!(r#"<p><a href="/blog/video/">Video drafts</a></p>{html}"#)
            };
            write_doc(route, &title, &body, None)?;
        }
    }
    Ok(())
}

/// Gives every section heading without an id the one its Markdown links use: "Windows compatibility" is at
/// `#windows-compatibility`, as on GitHub.
fn with_heading_ids(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html;
    while let Some(at) = rest.find("<h2>").into_iter().chain(rest.find("<h3>")).min() {
        let (open, inside) = (&rest[at..at + 3], &rest[at + 4..]);
        let title = inside.find("</h").map_or("", |end| &inside[..end]);
        let mut id = String::new();
        let mut skip = false; // inside a tag or an entity
        for ch in title.chars() {
            match ch {
                '<' | '&' => skip = true,
                '>' | ';' if skip => skip = false,
                _ if skip => {}
                ' ' => id.push('-'),
                _ if ch.is_alphanumeric() || ch == '-' || ch == '_' => id.extend(ch.to_lowercase()),
                _ => {}
            }
        }
        let _ = write!(out, "{}{open} id=\"{id}\">", &rest[..at]);
        rest = inside;
    }
    out + rest
}

fn markdown_doc(root: &Path, path: &str) -> Result<(String, String), String> {
    let content = source(root, path)?;
    let title = content
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("# "))
        .ok_or_else(|| format!("{path}: expected a document title"))?;
    Ok((title.replace('`', ""), content))
}

pub(super) fn with_site_metadata(page: String, prefix: &str) -> String {
    let discovery = llms::DESCRIBED_BY;
    // An app page links its own icons (dc-9oe02); the others take the site's.
    let icon = if page.contains(r#"rel="icon""#) {
        String::new()
    } else {
        format!(r#"<link rel="icon" href="{prefix}/favicon.ico">"#)
    };
    page.replacen("<title>", &format!("{icon}{discovery}<title>"), 1)
}

/// The small formula box for pages about something else (fxi1 pick 18): the cold-start field and
/// a link into the Formula Explorer. `box.js` loads the engine on first focus or click.
fn formula_box(prefix: &str) -> String {
    let formula = "=PMT(6.5%/12, 30*12, -250000)";
    format!(
        r#"<div class="site-live fx-box"><div id="onecalc" data-onecalc-site data-onecalc-box data-boot="{prefix}/explorer/boot.js" data-app-css="{prefix}/explorer/app.css"><div id="onecalc-loading" class="dna-fe-cold" data-onecalc-cold>
<p class="dna-fe-caption" id="onecalc-cold-caption">Monthly payment on a 250,000 loan at 6.5% over 30 years. Change any number.</p>
<label class="dna-fe-cold-label" for="onecalc-cold">Formula</label>
<textarea id="onecalc-cold" class="dna-fe-cold-field" rows="2" spellcheck="false" autocomplete="off">{formula}</textarea>
<p class="dna-fe-cold-note" id="onecalc-cold-status" role="status">Click the formula to calculate it here.</p>
</div></div><p class="fx-box-open"><a class="site-button" id="onecalc-box-open" href="/onecalc/">Open in the Formula Explorer</a></p></div>"#
    )
}

fn live_box(explorer: &str) -> Result<String, String> {
    let start = explorer
        .find(r#"<div id="onecalc">"#)
        .ok_or("Formula Explorer mount is missing")?;
    // The mount holds the cold-start field (a textarea in nested blocks), so it ends at its marker.
    let after = explorer[start..]
        .find("<!--/onecalc-->")
        .ok_or("Formula Explorer mount has no end marker <!--/onecalc-->")?
        + start;
    // A site mount: the page draws the title, the <main> landmark and the footer (fxi1 pick 22).
    let mount = explorer[start..after].replacen(
        r#"<div id="onecalc">"#,
        r#"<div id="onecalc" data-onecalc-site>"#,
        1,
    );
    Ok(format!(r#"<div class="site-live">{mount}</div>"#))
}

/// The exhibit HTML stays usable at its source location. The pack only rewrites its local assets.
fn fun_files(root: &Path) -> Result<Vec<String>, String> {
    // Keep tools and their outputs out of the site, including untracked local Python caches.
    let entries = fs::read_dir(root.join(FUN)).map_err(|e| format!("{FUN}: {e}"))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "exhibit filename is not UTF-8")?;
        if entry.path().is_file()
            && ["html", "css", "js"]
                .iter()
                .any(|ext| name.ends_with(&format!(".{ext}")))
        {
            names.push(name);
        }
    }
    names.extend(
        files_under(&root.join(FUN).join("vendor"))?
            .into_iter()
            .map(|name| format!("vendor/{name}")),
    );
    names.sort();
    Ok(names)
}

fn build_fun(root: &Path, output: &Path, prefix: &str) -> Result<String, String> {
    let files = fun_files(root)?;
    let mut count = 0;
    for name in files.iter().filter(|name| name.ends_with(".html")) {
        let mut page = source(root, &format!("{FUN}/{name}"))?;
        for asset in files.iter().filter(|name| !name.ends_with(".html")) {
            page = page.replace(
                &format!(r#"="{asset}""#),
                &format!(r#"="{prefix}/fun/{asset}""#),
            );
        }
        if name == "index.html" {
            page = page.replace(
                "<body>",
                r#"<body><a class="fun-return" href="/play/">← DNA Calc Playground</a>"#,
            );
        } else {
            count += 1;
        }
        if name == "number-text.html" {
            page = page.replace("../articles/last-bit-number-text.md", NUMBER_TEXT_ROUTE);
        }
        write_nested(
            &output.join("fun").join(name),
            with_site_metadata(page, prefix).as_bytes(),
        )?;
    }
    let index = source(root, &format!("{FUN}/index.html"))?;
    let (_, cards) = index
        .split_once("  <h2>")
        .ok_or("docs/fun/index.html has no exhibit headings")?;
    let (cards, _) = cards
        .split_once("  <footer>")
        .ok_or("docs/fun/index.html has no exhibit footer")?;
    let cards = format!("<h2>{cards}").replace(r#"class="grid""#, r#"class="site-grid""#);
    let cards = cards.replace(r#" href=""#, r#" href="/fun/"#);
    println!("SITE CONTENT {count} Playground exhibits");
    Ok(cards)
}

/// The daily puzzles as data for the page: docs/fun/daily-puzzles.json, safe inside a script element.
fn daily_data(root: &Path) -> Result<String, String> {
    let text = source(root, "docs/fun/daily-puzzles.json")?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("daily-puzzles.json: {e}"))?;
    let puzzles = value["puzzles"].as_array().map_or(0, Vec::len);
    if puzzles == 0 {
        return Err("daily-puzzles.json has no puzzles".into());
    }
    let compact = serde_json::to_string(&value).map_err(|e| e.to_string())?;
    Ok(compact.replace('<', "\\u003c"))
}

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut rendered = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            rendered.push(',');
        }
        rendered.push(c);
    }
    rendered
}

/// The share of answers that matched, always rounded down, so that only a full match reads 100%.
/// From 99.99% on it has a third decimal. `matchShare` in docs/fun/chart-styles.js does the same.
fn share(matched: u64, total: u64) -> String {
    if matched == total {
        return "100%".to_owned();
    }
    let thousandths = u128::from(matched) * 100_000 / u128::from(total);
    let (whole, part) = (thousandths / 1000, thousandths % 1000);
    if thousandths >= 99_990 {
        format!("{whole}.{part:03}%")
    } else {
        format!("{whole}.{:02}%", part / 10)
    }
}

fn metric(title: &str, matched: u64, total: u64, evidence: &str) -> Result<String, String> {
    if total == 0 || matched > total {
        return Err(format!("invalid totals for {title}"));
    }
    let rate = share(matched, total);
    Ok(format!(
        r#"<section class="site-metric"><p class="site-kicker">Preview · {title}</p><strong>{rate}</strong><p>{} of {} matched · {} failed</p><p class="site-note">{evidence}</p></section>"#,
        number(matched),
        number(total),
        number(total - matched)
    ))
}

struct Measured {
    matched: u64,
    total: u64,
    evidence: String,
}

fn corpus_counts(root: &Path) -> Result<Measured, String> {
    let plan = source(root, RELEASES)?;
    let baseline = plan
        .lines()
        .find(|line| line.contains("formula cells (commit "))
        .ok_or_else(|| format!("{RELEASES}: missing the oracle corpus baseline"))?;
    let (counts, rest) = baseline
        .trim()
        .split_once(" formula cells (commit ")
        .ok_or_else(|| format!("{RELEASES}: invalid oracle corpus baseline"))?;
    let (matched, total) = counts.split_once(" of ").ok_or("missing corpus counts")?;
    let (commit, _) = rest.split_once(')').ok_or("missing corpus commit")?;
    let date = cargo::git(root, &["show", "-s", "--format=%cs", commit])?;
    let manifest = cargo::git(root, &["show", &format!("{commit}:Cargo.toml")])?;
    let version = super::version_from_manifest(&manifest)?;
    let evidence = format!(
        "Oracle workbook formula cells · Linux · {} · {} · v{}",
        date.trim(),
        escape(commit),
        escape(&version)
    );
    let numeric = |n: &str| {
        n.replace(',', "")
            .parse::<u64>()
            .map_err(|e| format!("oracle corpus count: {e}"))
    };
    Ok(Measured {
        matched: numeric(matched)?,
        total: numeric(total)?,
        evidence,
    })
}

/// The full bank's totals, its function count and how many functions match on every row.
fn bank_counts(root: &Path) -> Result<(Measured, u64, u64), String> {
    let table = source(root, WITNESS)?;
    let (matched, total, functions, clean) = bank_totals(&table)?;
    let origin = cargo::git(root, &["log", "-1", "--format=%cs · %h", "--", WITNESS])?;
    let evidence = format!(
        "{functions} functions · {} · witness-status.tsv",
        origin.trim()
    );
    Ok((
        Measured {
            matched,
            total,
            evidence,
        },
        functions,
        clean,
    ))
}

/// From the text of `witness-status.tsv`: the full bank's matched and total rows, its function
/// count and how many functions match on every row. Columns are found by name.
pub(crate) fn bank_totals(table: &str) -> Result<(u64, u64, u64, u64), String> {
    let mut rows = table
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>());
    let headers = rows.next().ok_or("missing witness-status header")?;
    let col = |name: &str| {
        headers
            .iter()
            .position(|label| *label == name)
            .ok_or_else(|| format!("{WITNESS}: missing {name} column"))
    };
    let [bank, rows_col, matched_col] = [col("bank")?, col("rows")?, col("matched")?];
    let mut functions = 0;
    let mut clean = 0;
    let mut total = 0;
    let mut matched = 0;
    for row in rows.filter(|row| row.get(bank).copied() == Some("full")) {
        let count = |i| {
            row.get(i)
                .and_then(|v: &&str| v.parse::<u64>().ok())
                .ok_or_else(|| format!("{WITNESS}: invalid full-bank row {row:?}"))
        };
        functions += 1;
        clean += u64::from(count(rows_col)? == count(matched_col)?);
        total += count(rows_col)?;
        matched += count(matched_col)?;
    }
    Ok((matched, total, functions, clean))
}

/// `{{explore:FORMULA}}` becomes a link that opens the formula in Formula Explorer, encoded by
/// the same `FormulaLink` the application reads.
fn explore_links(mut contents: String) -> Result<String, String> {
    const OPEN: &str = "{{explore:";
    while let Some(start) = contents.find(OPEN) {
        let end = contents[start..]
            .find(")}}")
            .map(|at| start + at + 1)
            .ok_or("unclosed {{explore:}} placeholder")?;
        let formula = &contents[start + OPEN.len()..end];
        let link = format!(
            r#"<a href="{}{}"><code>{}</code></a>"#,
            calc_skin::site::SitePage::Explorer.route(),
            calc_skin::FormulaLink(formula.to_owned()).fragment(),
            escape(formula)
        );
        contents.replace_range(start..end + 2, &link);
    }
    Ok(contents)
}

fn hash_name(function: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in function.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out
}

fn fuzz_section(root: &Path) -> Result<String, String> {
    let rows = crate::fuzz::smart::table::read(&source(root, FUZZ_STATUS)?)?;
    let mut html = String::from("<h2>What the function fuzzer has asked Excel</h2>");
    let [asked, agreed, last_bits, open] = [
        rows.iter().map(|r| r.asked).sum::<u64>(),
        rows.iter().map(|r| r.agreed).sum(),
        rows.iter().map(|r| r.last_bits).sum(),
        rows.iter().map(|r| r.open).sum(),
    ];
    if asked > 0 {
        let evidence = format!(
            "{} functions · {} in the last bits · {} open differences · last visit {} · fuzz-status.tsv",
            number(rows.iter().filter(|r| r.asked > 0).count() as u64),
            number(last_bits),
            number(open),
            escape(rows.iter().map(|r| r.last.as_str()).max().unwrap_or("-")),
        );
        let _ = write!(html, r#"<div class="site-metrics">{}</div>"#, metric("Fuzzer questions", agreed, asked, &evidence)?);
        html.push_str(
            r#"<div class="site-table"><table><thead><tr><th>Function</th><th>Asked</th><th>Agreed</th><th>Last bits</th><th>Open differences</th><th>Behaviours settled</th><th>Last visit</th></tr></thead><tbody>"#,
        );
        for row in &rows {
            let _ = write!(
                html,
                r#"<tr><th scope="row"><a href="/fun/function-bank.html#{}">{}</a></th><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} / {}</td><td>{}</td></tr>"#,
                escape(&hash_name(&row.function)),
                escape(&row.function),
                number(row.asked),
                number(row.agreed),
                number(row.last_bits),
                number(row.open),
                number(row.settled),
                number(row.seen),
                escape(&row.last),
            );
        }
        html.push_str("</tbody></table></div>");
    }
    html.push_str(
        r#"<p class="site-note">From <code>crates/calc-func/fuzz-status.tsv</code>, which <code>cargo xtask fuzz smart keep</code> writes from the fuzzer's visits since 23 December 2026. A behaviour is settled when Excel has agreed on a case that shows it. Agreed counts what matched when it was asked; differences repaired since stay in that count. Open differences are those that were still there when the table was last made. The fuzzers before it made 1.8 billion comparisons with Excel. Browse full function cards in the <a href="/fun/function-bank.html">Function Bank</a>.</p>"#,
    );
    Ok(html)
}

/// The test portfolio's three totals (PF.4, dc-lt5jh; design section 6), each from its committed
/// file: canary rows (the row lines of the canary files, one file per function and its
/// aliases); rows awaiting an Intel Excel reading (`class-status.tsv`: on each Intel class line,
/// the rows that differ from the reference reading less those read on that class); and
/// functions with a portfolio in place (design section 9.1), counted only once a function with a
/// canary file also has captured batches in `batch-status.tsv` (GB.8), which no function has yet.
fn portfolio_section(root: &Path) -> Result<String, String> {
    let mut files = 0u64;
    let mut canary_rows = 0u64;
    let mut functions = std::collections::BTreeSet::new();
    if let Ok(entries) = fs::read_dir(root.join(CANARIES)) {
        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        paths.sort();
        for path in paths {
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut lines = text.lines().filter(|l| !l.trim().is_empty());
            let header: Value = serde_json::from_str(lines.next().unwrap_or_default())
                .map_err(|e| format!("{}: header: {e}", path.display()))?;
            let name = header["function"]
                .as_str()
                .ok_or_else(|| format!("{}: header names no function", path.display()))?;
            functions.insert(name.to_owned());
            for alias in header["aliases"].as_array().into_iter().flatten() {
                if let Some(alias) = alias.as_str() {
                    functions.insert(alias.to_owned());
                }
            }
            files += 1;
            canary_rows += lines.count() as u64;
        }
    }
    let mut awaiting = 0u64;
    let mut awaiting_functions = std::collections::BTreeSet::new();
    if let Ok(table) = fs::read_to_string(root.join(CLASS_STATUS)) {
        let mut rows = table.lines().map(|line| line.split('\t').collect::<Vec<_>>());
        let headers = rows.next().ok_or("missing class-status header")?;
        let col = |name: &str| {
            headers
                .iter()
                .position(|label| *label == name)
                .ok_or_else(|| format!("{CLASS_STATUS}: missing {name} column"))
        };
        let [function, class, differs, read] = [
            col("function")?,
            col("platform_class")?,
            col("differs")?,
            col("read_on_class")?,
        ];
        for row in rows {
            let intel = row
                .get(class)
                .is_some_and(|c| c.starts_with("hard/INTEL-") || *c == "soft-intel");
            if !intel {
                continue;
            }
            let count = |i: usize| {
                row.get(i)
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or_else(|| format!("{CLASS_STATUS}: invalid row {row:?}"))
            };
            let waiting = count(differs)?.saturating_sub(count(read)?);
            if waiting > 0 {
                awaiting += waiting;
                awaiting_functions.insert(row[function].to_owned());
            }
        }
    }
    // Verified generator batches (GB.8): every captured function, and the reference class's
    // distinct invocations and distinct discrepancies (plan section 6.2: counts, never a rate).
    let mut batched = std::collections::BTreeSet::new();
    let mut batch_functions = std::collections::BTreeSet::new();
    let (mut batch_distinct, mut batch_discrepancies) = (0u64, 0u64);
    if let Ok(table) = fs::read_to_string(root.join(BATCH_STATUS)) {
        let mut rows = table.lines().map(|line| line.split('\t').collect::<Vec<_>>());
        let headers = rows.next().ok_or("missing batch-status header")?;
        let col = |name: &str| {
            headers
                .iter()
                .position(|label| *label == name)
                .ok_or_else(|| format!("{BATCH_STATUS}: missing {name} column"))
        };
        let [function, class, distinct, discrepancies] = [
            col("function")?,
            col("platform_class")?,
            col("distinct")?,
            col("distinct_discrepancies")?,
        ];
        for row in rows.filter(|row| row.len() > 1) {
            let name = row[function].to_owned();
            batched.insert(name.clone());
            if row.get(class).copied() != Some(REFERENCE_CLASS) {
                continue;
            }
            let count = |i: usize| {
                row.get(i)
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or_else(|| format!("{BATCH_STATUS}: invalid row {row:?}"))
            };
            batch_distinct += count(distinct)?;
            batch_discrepancies += count(discrepancies)?;
            batch_functions.insert(name);
        }
    }
    let in_place = functions.iter().filter(|f| batched.contains(*f)).count() as u64;
    let mut html = String::from("<h2>Per-function test portfolio</h2>");
    let _ = write!(
        html,
        r#"<div class="site-table"><table><thead><tr><th>Total</th><th>Count</th><th>From</th></tr></thead><tbody><tr><th scope="row">Functions with a portfolio in place</th><td>{}</td><td>a canary file and batches captured at the reference key (<code>batch-status.tsv</code>, GB.8): no function has captured batches yet</td></tr><tr><th scope="row">Canary rows</th><td>{}</td><td>{} canary files, {} functions with their aliases (<code>crates/calc-func/tests/canaries</code>)</td></tr><tr><th scope="row">Distinct invocations in verified generator batches</th><td>{}</td><td>{} functions with at least one batch; {} distinct discrepancies beside them (<code>crates/calc-func/batch-status.tsv</code>, reference class)</td></tr><tr><th scope="row">Rows awaiting an Intel Excel reading</th><td>{}</td><td>{} functions (<code>crates/calc-func/class-status.tsv</code>, Intel class lines)</td></tr></tbody></table></div>"#,
        number(in_place),
        number(canary_rows),
        number(files),
        number(functions.len() as u64),
        number(batch_distinct),
        number(batch_functions.len() as u64),
        number(batch_discrepancies),
        number(awaiting),
        number(awaiting_functions.len() as u64),
    );
    html.push_str(
        r#"<p class="site-note">The workbook and bank counts above are the reference class's: hard x87 on the Ryzen that runs Excel. Rows of another platform class are shown apart and never folded into them; a row that awaits a reading is neither a pass nor a failure. Per function in the <a href="/fun/function-bank.html">Function Bank</a>.</p>"#,
    );
    Ok(html)
}

/// The build that this site is. The apps under /app/ and /onecalc/ are packed with it.
fn builds_table(version: &str, commit: &str, built: &str) -> String {
    format!(
        r#"<h2>Web build</h2><div class="site-table"><table><thead><tr><th>Build</th><th>Version</th><th>Built UTC</th><th>Source commit</th></tr></thead><tbody><tr><td>This website, with DNA Calc and the Formula Explorer in it</td><td>{version}</td><td>{built}</td><td><code>{commit}</code></td></tr></tbody></table></div>"#
    )
}

#[derive(Deserialize)]
struct VbaCounts {
    matched: u64,
    mismatched: u64,
    refused: u64,
    missing: u64,
}

fn vba_table(root: &Path) -> Result<String, String> {
    let baseline: BTreeMap<String, BTreeMap<String, VbaCounts>> =
        serde_json::from_str(&source(root, VBA)?).map_err(|e| format!("{VBA}: {e}"))?;
    let mut html = String::from(
        r#"<div class="site-table"><table><thead><tr><th>Project / route</th><th>Matched</th><th>Mismatched</th><th>Refused</th><th>Missing</th></tr></thead><tbody>"#,
    );
    for (platform, routes) in baseline {
        for (name, cases) in routes {
            let _ = write!(
                html,
                "<tr><th scope=\"row\">{} ({})</th><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape(&name),
                escape(&platform),
                cases.matched,
                cases.mismatched,
                cases.refused,
                cases.missing
            );
        }
    }
    html.push_str("</tbody></table></div>");
    Ok(html)
}

/// The levels of macro security in the program's own words (`MacroSecurity::meaning`).
fn macro_levels() -> String {
    let mut html = String::from(
        r#"<div class="site-table"><table><thead><tr><th scope="col">Level</th><th scope="col">What it means</th></tr></thead><tbody>"#,
    );
    for level in calc_skin::MacroSecurity::ALL {
        let _ = write!(
            html,
            r#"<tr><th scope="row">{}</th><td>{}</td></tr>"#,
            escape(level.label()),
            escape(level.meaning())
        );
    }
    html.push_str("</tbody></table></div>");
    html
}

fn runner_commands(root: &Path) -> Result<String, String> {
    let runner = source(root, "deploy/linux/README.txt")?;
    let lines = runner
        .lines()
        .filter_map(|line| line.strip_prefix("  dnacalc "))
        .map(|command| format!("dnacalc {command}"))
        .collect::<Vec<_>>();
    if lines.is_empty() {
        return Err("Linux runner README has no commands".to_owned());
    }
    Ok(markdown(&format!("```text\n{}\n```", lines.join("\n"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: xtask-harness is a native package.
    #[test]
    fn a_share_reads_100_only_when_every_answer_matched() {
        assert_eq!(share(4_981_263, 4_981_510), "99.995%");
        assert_eq!(share(9_999_999, 10_000_000), "99.999%");
        assert_eq!(share(78_368, 78_392), "99.96%");
        assert_eq!(share(430_714, 434_400), "99.15%");
        assert_eq!(share(7, 7), "100%");
        assert_eq!(share(0, 7), "0.00%");
    }

    /// Native-only: xtask-harness is a native package.
    #[test]
    fn every_site_page_an_application_links_to_is_built() {
        for page in calc_skin::site::SitePage::ALL {
            let route = page.route();
            let built = PAGES_BY_ROUTE
                .iter()
                .any(|(built, ..)| format!("/{built}") == route)
                || route == "/app/"
                || HELP.iter().any(|(_, built, _)| *built == route);
            assert!(built, "{route} is linked from an application and not built");
        }
    }

    /// Native-only: xtask-harness is a native package.
    #[test]
    fn an_explore_placeholder_becomes_the_link_formula_explorer_reads() {
        let html = explore_links("Open {{explore:=SUM({1,2},3)}} now".to_owned()).unwrap();
        assert_eq!(
            html,
            r#"Open <a href="/onecalc/#f=%3DSUM%28%7B1%2C2%7D%2C3%29"><code>=SUM({1,2},3)</code></a> now"#
        );
        let href = html.split('"').nth(1).unwrap();
        let fragment = &href[href.find('#').unwrap()..];
        assert_eq!(
            calc_skin::FormulaLink::from_fragment(fragment),
            Some(calc_skin::FormulaLink("=SUM({1,2},3)".into()))
        );
        assert!(explore_links("{{explore:=SUM(1".to_owned()).is_err());
    }

    /// Native-only: builds site content from the checkout into a temporary directory.
    #[test]
    fn preview_renders_the_articles_grid_guide_and_video_drafts() {
        let ws = Workspace {
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            members: Vec::new(),
        };
        let output = std::env::temp_dir().join(format!("site-content-{}", std::process::id()));
        let result = (|| {
            for include_drafts in [false, true] {
                let dir = output.join(if include_drafts { "preview" } else { "public" });
                let explorer = r#"<div id="onecalc"></div><!--/onecalc-->"#;
                build(
                    &ws,
                    &dir,
                    "/assets/test",
                    r#"<title>App</title><link href="app.css"><script src="boot.js"></script>"#,
                    explorer,
                    "0123456789012345678901234567890123456789",
                    "0.2.0",
                    "2026-11-22",
                    include_drafts,
                )?;
                for route in [
                    "articles/index.html",
                    "articles/last-bit-normsinv/index.html",
                    "articles/last-bit-gamma/index.html",
                    "articles/last-bit-number-text/index.html",
                    "help/classic-grid/index.html",
                    "articles/last-bit-status/index.html",
                    "articles/calcvba-variant/index.html",
                ] {
                    source(&dir, route)?;
                }
                let daily = source(&dir, "daily/index.html")?;
                assert!(daily.contains(r#"<script src="/assets/test/daily.js" defer></script>"#));
                assert!(daily.contains(r#"id="daily-data""#));
                assert!(daily.contains("newcomer-01") && daily.contains("expert-30"));
                assert!(!daily.contains("{{daily_data}}"));
                let status = source(&dir, "articles/last-bit-status/index.html")?;
                assert!(status.contains(r#"href="/articles/last-bit-gamma/""#));
                let explorer = source(&dir, "onecalc/index.html")?;
                assert!(explorer.contains(r#"<body class="site" data-onecalc-standalone>"#));
                let home = source(&dir, "index.html")?;
                // dc-dya55: the hero is a short h1 and a lede without figures; the figures come
                // where the reader asks whether workbooks calculate as Excel does.
                assert!(home.contains(r#"<h1 id="home-heading">Excel workbooks, without Excel.</h1>"#));
                let copy = home
                    .split(r#"<div class="site-copy">"#)
                    .nth(1)
                    .and_then(|rest| rest.split(r#"<div class="site-sheet""#).next())
                    .expect("the hero copy");
                let words: String = copy
                    .split('<')
                    .filter_map(|part| part.split_once('>').map(|(_, text)| text))
                    .collect();
                assert!(!words.chars().any(|c| c.is_ascii_digit()), "a figure in the hero: {words}");
                let evidence = home
                    .split(r#"aria-labelledby="evidence-heading""#)
                    .nth(1)
                    .and_then(|rest| rest.split("</section>\n<section").next())
                    .expect("the Compared with Excel section");
                assert!(evidence.contains("Does DNA Calc calculate a workbook as Excel does?"));
                assert!(evidence.contains("Every mismatch is counted and published."));
                assert!(evidence.contains(" matched · "), "the figures: {evidence}");
                assert!(home.contains(r#"href="/onecalc/#f=%3DNORM.S.INV%280.975%29""#));
                for pillar in ["views", "automation", "engine", "platforms", "agents"] {
                    assert!(home.contains(&format!(r#"href="/{pillar}/""#)), "{pillar}");
                    let page = source(&dir, &format!("{pillar}/index.html"))?;
                    // The page for agents is in the footer and out of the menu (owner, 2026-12-25).
                    assert_eq!(page.contains(r#"aria-current="page""#), pillar != "agents", "{pillar}");
                }
                let status_page = source(&dir, "status/index.html")?;
                assert!(status_page.contains("<h2>What the function fuzzer has asked Excel</h2>"));
                assert!(status_page.contains("crates/calc-func/fuzz-status.tsv"));
                let vba = source(&dir, "developers/vba/index.html")?;
                assert!(vba.contains(r#"href="/articles/calcvba-variant/""#));
                let gamma = source(&dir, "articles/last-bit-gamma/index.html")?;
                assert!(gamma.contains(r#"href="/articles/last-bit-normsinv/""#));
                assert!(gamma.contains(r#"<td class="markdown-align-right">"#));
                assert!(!gamma.contains(r#" style="text-align:"#));
                let help = source(&dir, "help/index.html")?;
                assert!(help.contains(r#"href="/help/macros/""#) && !help.contains(r#"href="macros.md""#));
                assert!(source(&dir, "help/macros/index.html")?.contains(r#"href="/help/add-ins/""#));
                assert!(source(&dir, "help/add-ins/index.md")?.contains("](/help/macros/)"));
                for &(file, route, _) in HELP {
                    let text = source(&dir, &format!("{}index.md", &route[1..]))?;
                    for link in text.split("](").skip(1).filter_map(|part| part.split_once(')')).map(|(link, _)| link) {
                        // A page that HELP doesn't name keeps the name of its file here, which nothing answers to.
                        let page = link.split('#').next().unwrap_or_default();
                        assert!(page.contains('/') || !page.ends_with(".md"), "{file}: {link} is not in HELP");
                        let Some((page, place)) = link.split_once('#') else { continue };
                        let page = if page.is_empty() { route } else { page };
                        if page.starts_with("/help/") {
                            let html = source(&dir, &format!("{}index.html", &page[1..]))?;
                            assert!(html.contains(&format!(r#" id="{place}""#)), "{file}: {link} leads nowhere");
                        }
                    }
                }
                let automation = source(&dir, "automation/index.html")?;
                for level in calc_skin::MacroSecurity::ALL {
                    assert!(automation.contains(level.meaning()), "{}", level.label());
                }
                let skill = source(&dir, "SKILL.md")?;
                let skills: serde_json::Value =
                    serde_json::from_str(&source(&dir, ".well-known/agent-skills/index.json")?).expect("the skills index");
                assert_eq!(skills["skills"][0]["name"], "dnacalc");
                assert_eq!(skills["skills"][0]["url"], "/SKILL.md");
                assert_eq!(
                    skills["skills"][0]["digest"],
                    format!("sha256:{}", calc_verdict::sha256_hex(skill.as_bytes()))
                );
                let guide = source(&dir, "help/classic-grid/index.html")?;
                assert!(guide.contains("<table>"));
                let index = source(&dir, "llms.txt")?;
                assert!(index.starts_with("# DNA Calc\n\n> "));
                assert!(index.contains("https://dnacalc.com/developers/calcfunc/#links"));
                assert!(index.contains("(https://dnacalc.com/developers/calcfunc/)"));
                assert!(index.contains("https://dnacalc.com/daily/"));
                // fxi1 picks 16, 17: the CalcFunc page with its Markdown edition, and the rooms.
                let calcfunc = source(&dir, "developers/calcfunc/index.html")?;
                assert!(calcfunc.contains("calc_func::{EvalServices"), "the doctest is on the page");
                assert!(calcfunc.contains(r#"<h2 id="embedding">"#) && calcfunc.contains(r#"<h2 id="links">"#));
                assert!(!calcfunc.contains("&lt;h2") && !calcfunc.contains("{#"), "no markup shown as text");
                assert!(calcfunc.contains(r#"<a href="https://dnacalc.com/onecalc/#f=%3DROUND%282.345%2C2%29">"#));
                assert!(source(&dir, "developers/calcfunc/index.md")?.contains("FUNC.ROUND.json"));
                assert!(calcfunc.contains(r#"<h2 id="libraries">"#), "the old anchor stays");
                let libraries = source(&dir, "libraries/index.html")?;
                for id in ["functions", "formulas", "workbooks", "python", "csharp", "powershell", "javascript", "c", "vba"] {
                    assert!(libraries.contains(&format!(r##"href="#{id}""##)) && libraries.contains(&format!(r#" id="{id}""#)), "{id}");
                }
                assert!(!libraries.contains("{#") && index.contains("https://dnacalc.com/libraries/"));
                let rooms = source(&dir, "onecalc/gallery/index.html")?;
                assert!(rooms.contains(r#"href="/onecalc/gallery/hall-of-shame/""#));
                let room = source(&dir, "onecalc/gallery/recursion/index.html")?;
                assert!(room.contains(r#"data-gallery-plate="lambda-factorial""#));
                assert!(room.contains("from=plate:lambda-factorial"));
                let explorer = source(&dir, "onecalc/index.html")?;
                assert!(explorer.contains(r#"id="embedding""#), "the old anchor stays as a pointer");
                assert!(explorer.contains(r##"href="#formula""##), "the skip link lands in the formula");
                assert_eq!(explorer.matches("<h1").count(), 1);
                let home = source(&dir, "index.html")?;
                assert!(home.contains("data-onecalc-box") && !home.contains("explorer/boot.js\"></script>"));
                assert!(index.contains("https://dnacalc.com/articles/calcvba-variant/index.md"));
                assert!(index.contains("https://dnacalc.com/articles/last-bit-status/index.md"));
                for handbook in [
                    "llms.txt",
                    "catalogue/index.html",
                    "functions/ROUND.html",
                    "api/functions/FUNC.ROUND.json",
                    "api/index.json",
                    "notes/index.html",
                    "api/notes.json",
                ] {
                    assert!(index.contains(&format!("https://handbook.dnacalc.com/{handbook})")));
                }
                assert!(!index.contains("https://app.dnacalc.com/"));
                assert!(!index.contains("/blog/video/"));
                assert!(!index.contains("/download/release-notes"));
                assert!(guide.contains(r#"rel="describedby" href="/llms.txt""#));
                assert!(guide.contains(
                    r#"rel="alternate" type="text/markdown" href="/help/classic-grid/index.md""#
                ));
                let gamma_md = source(&dir, "articles/last-bit-gamma/index.md")?;
                assert!(gamma_md.contains("](/articles/last-bit-normsinv/)"));
                assert!(!dir.join("developers/engine/index.md").exists());
                assert!(!dir.join("blog/video/index.md").exists());
                let blog = source(&dir, "blog/index.html")?;
                assert_eq!(blog.contains(r#"href="/blog/video/""#), include_drafts);
                assert_eq!(dir.join("blog/video/index.html").is_file(), include_drafts);
                if include_drafts {
                    let episode = source(&dir, "blog/video/03-how-we-match-excel/index.html")?;
                    assert!(
                        episode.contains(r#"href="/blog/2026-11-21-checking-excel-answers.html""#)
                    );
                }
            }
            assert_eq!(
                source(&output.join("public"), "llms.txt")?,
                source(&output.join("preview"), "llms.txt")?
            );

            let blog_root = output.join("blog-source");
            for (name, status) in [("ready", "published"), ("review", "draft")] {
                write_nested(
                    &blog_root.join(format!("docs/site/blog/2026-11-22-{name}.md")),
                    format!("# A {name} post\nTags: grid\nStatus: {status}\n\nUse **cells**.\n")
                        .as_bytes(),
                )?;
            }
            let layout = Layout {
                prefix: "/assets/test",
                explorer: "",
            };
            for include_drafts in [false, true] {
                let dir = output.join(if include_drafts {
                    "blog-preview"
                } else {
                    "blog-public"
                });
                let mut index = Index::default();
                let count = blog::build(
                    &blog_root,
                    &dir,
                    CONTENT_HOST,
                    include_drafts,
                    Some((&layout, &mut index)),
                )?;
                assert_eq!(count, 1 + usize::from(include_drafts));
                index.write(&dir)?;
                let discovery = source(&dir, "llms.txt")?;
                assert!(discovery.contains("/blog/2026-11-22-ready.md"));
                assert!(!discovery.contains("/blog/2026-11-22-review"));
                let edition = source(&dir, "blog/2026-11-22-ready.md")?;
                assert!(edition.ends_with("Use **cells**.\n"));
                let html = source(&dir, "blog/2026-11-22-ready.html")?;
                assert!(html.contains(r#"type="text/markdown" href="/blog/2026-11-22-ready.md""#));
                assert!(!dir.join("blog/2026-11-22-review.md").exists());
                if include_drafts {
                    let html = source(&dir, "blog/2026-11-22-review.html")?;
                    assert!(!html.contains(r#"type="text/markdown""#));
                }
            }
            Ok::<_, String>(())
        })();
        let _ = fs::remove_dir_all(output);
        result.unwrap();
    }

    /// Native-only: writes temporary canary, class-status and batch-status files and checks the
    /// three portfolio totals of /status (PF.4).
    #[test]
    fn status_portfolio_totals_come_from_the_committed_files() {
        let base =
            std::env::temp_dir().join(format!("dnacalc-site-portfolio-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let empty = portfolio_section(&base).unwrap();
        assert!(empty.contains(r#"Canary rows</th><td>0</td><td>0 canary files, 0 functions"#));
        fs::create_dir_all(base.join(CANARIES)).unwrap();
        fs::write(
            base.join(CANARIES).join("BINOM.DIST.jsonl"),
            "{\"function\":\"BINOM.DIST\",\"aliases\":[\"BINOMDIST\"]}\n{}\n{}\n{}\n",
        )
        .unwrap();
        fs::write(base.join(CANARIES).join("BINOM.DIST.axes.json"), "{}").unwrap();
        fs::write(
            base.join(CLASS_STATUS),
            "function\tlayer\tplatform_class\tbackend\trows\tequal_reference\tdiffers\tread_on_class\tmatched_on_class\towning_bead\tcommit\n\
             LN\tfull\thard/INTEL-6-60\thard\t1685\t1672\t13\t0\t0\tdc-ymjf.7\tc\n\
             LN\tfull\tsoft-amd\tsoft-amd\t1685\t1679\t6\t0\t0\tdc-as2q1\tc\n\
             EXP\tfull\thard/INTEL-6-60\thard\t10\t8\t2\t2\t1\tdc-ymjf.7\tc\n",
        )
        .unwrap();
        let html = portfolio_section(&base).unwrap();
        assert!(html.contains("with a portfolio in place</th><td>0</td>"));
        assert!(html.contains(r#"Canary rows</th><td>3</td><td>1 canary files, 2 functions"#));
        assert!(html.contains("Rows awaiting an Intel Excel reading</th><td>13</td><td>1 functions"));
        assert!(html.contains("verified generator batches</th><td>0</td><td>0 functions with at least one batch; 0 distinct discrepancies"));
        fs::write(
            base.join(BATCH_STATUS),
            "function\tbatch\tdistinct\tdistinct_discrepancies\tplatform_class\n\
             BINOMDIST\ta\t4294290\t9\thard/AMD-23-96\n\
             BINOMDIST\tb\t1000000\t0\thard/AMD-23-96\n\
             BINOMDIST\ta\t4294290\t66\tsoft-amd\n\
             POWER\ty\t10\t1\thard/INTEL-6-60\n",
        )
        .unwrap();
        let html = portfolio_section(&base).unwrap();
        fs::remove_dir_all(&base).unwrap();
        assert!(html.contains("with a portfolio in place</th><td>1</td>"));
        assert!(html.contains("verified generator batches</th><td>5,294,290</td><td>1 functions with at least one batch; 9 distinct discrepancies"));
    }

    /// Native-only: writes a temporary fuzz-status.tsv and checks the fuzzer's part of /status.
    #[test]
    fn status_shows_what_the_fuzzer_has_asked() {
        use crate::fuzz::smart::table::{Line, text};
        let base = std::env::temp_dir().join(format!("dnacalc-site-fuzz-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let path = base.join(FUZZ_STATUS);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text(&[])).unwrap();
        let empty = fuzz_section(&base).unwrap();
        assert!(empty.contains("since 23 December 2026") && !empty.contains("<table>"));

        let line = |function: &str, asked, agreed, open, last: &str| Line {
            function: function.to_owned(),
            visits: 1,
            asked,
            agreed,
            open,
            settled: 7,
            seen: 9,
            last: last.to_owned(),
            engine: "abcdef1234".to_owned(),
            ..Line::default()
        };
        let lines = [line("IRR", 1200, 1150, 3, "2026-12-24"), line("NORM.S.INV", 500, 500, 0, "2026-12-23"), line("ACOT", 0, 0, 0, "2026-12-23")];
        fs::write(&path, text(&lines)).unwrap();
        let html = fuzz_section(&base).unwrap();
        assert!(html.contains("1,650 of 1,700 matched"), "{html}");
        assert!(html.contains("2 functions · 0 in the last bits · 3 open differences · last visit 2026-12-24"));
        assert!(html.contains(r#"href="/fun/function-bank.html#NORM-S-INV">NORM.S.INV</a>"#));
        assert!(html.contains("<td>1,200</td><td>1,150</td><td>0</td><td>3</td><td>7 / 9</td><td>2026-12-24</td>"));
        let _ = fs::remove_dir_all(&base);
    }

    /// Native-only: builds the cb25 IRR transcript viewer from the checkout into a temporary directory.
    #[test]
    fn irr_transcript_viewer_is_packed_csp_clean_and_linked() {
        let ws = Workspace {
            root: Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
            members: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!("site-irr-transcript-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let result = (|| {
            build(
                &ws,
                &dir,
                "/assets/test",
                r#"<title>App</title><link href="app.css"><script src="boot.js"></script>"#,
                r#"<div id="onecalc"></div><!--/onecalc-->"#,
                "0123456789012345678901234567890123456789",
                "0.2.0",
                "2026-11-24",
                false,
            )?;
            let page = source(&dir, "articles/last-bit-irr-transcript/index.html")?;
            assert!(page.starts_with("<!doctype html>"));
            assert!(page.contains("<html ") && page.contains("</html>"));
            assert!(page.contains(r#"rel="describedby" href="/llms.txt""#));
            assert!(page.contains(r#"href="/articles/""#));
            assert!(page.contains(r#"href="viewer.css""#));
            assert!(page.contains(r#"src="overlay.js""#));
            assert!(page.contains(r#"src="viewer.js""#));
            // Site CSP: no inline styles, no inline scripts, no external font links.
            assert!(!page.contains("<style"));
            assert!(!page.contains("style="));
            assert!(!page.contains("<script>"));
            assert!(!page.contains("fonts.googleapis.com"));

            let css = source(&dir, "articles/last-bit-irr-transcript/viewer.css")?;
            assert!(css.contains("--irr:"));
            assert!(!css.contains("fonts.googleapis.com"));

            let js = source(&dir, "articles/last-bit-irr-transcript/viewer.js")?;
            assert!(js.contains("fetch('data.json')"));
            assert!(js.contains("fetch('review.json')"));
            assert!(!js.contains("style=\""));

            let overlay = source(&dir, "articles/last-bit-irr-transcript/overlay.js")?;
            assert!(overlay.contains("window.OVERLAY"));

            let data: Value =
                serde_json::from_str(&source(&dir, "articles/last-bit-irr-transcript/data.json")?)
                    .map_err(|e| format!("data.json: {e}"))?;
            assert!(data["steps"].as_array().is_some_and(|s| !s.is_empty()));

            let review: Value = serde_json::from_str(&source(
                &dir,
                "articles/last-bit-irr-transcript/review.json",
            )?)
            .map_err(|e| format!("review.json: {e}"))?;
            assert!(review["review"].as_str().is_some_and(|s| !s.is_empty()));

            let articles = source(&dir, "articles/index.html")?;
            let transcript_pos = articles
                .find(r#"href="/articles/last-bit-irr-transcript/""#)
                .ok_or("articles/index.html missing IRR transcript link")?;
            let vba_pos = articles
                .find(r#"href="/articles/calcvba-variant/""#)
                .ok_or("articles/index.html missing calcvba-variant link")?;
            assert!(
                transcript_pos < vba_pos,
                "IRR transcript link should appear with the other last-bit articles"
            );

            let status = source(&dir, "articles/last-bit-status/index.html")?;
            assert!(status.contains(r#"href="/articles/last-bit-irr-transcript/""#));
            let status_md = source(&dir, "articles/last-bit-status/index.md")?;
            assert!(status_md.contains("](/articles/last-bit-irr-transcript/)"));

            let index = source(&dir, "llms.txt")?;
            assert!(index.contains("https://dnacalc.com/articles/last-bit-irr-transcript/"));
            Ok::<_, String>(())
        })();
        let _ = fs::remove_dir_all(&dir);
        result.unwrap();
    }

    /// dc-cj2p5 (owner, 2026-12-06): the site separates content with space, type and a shift of
    /// background, not lines. A border, outline or shadow is drawn only where it means
    /// something: the example worksheet's cells, a text input, focus, a target row or the
    /// selected cell. Every other rule draws none (a transparent border, which keeps a control's
    /// size and shows in forced colours, is allowed).
    /// Native-only: xtask-harness is a native package.
    #[test]
    fn site_css_draws_lines_only_where_they_mean_something() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let css = source(&root, "docs/site/site.css").unwrap();
        let lined = [".site-sheet :is(th,td)", ".site .handbook-search input"];
        let marks = [":focus", ":target", ".selected"];
        let quiet = |value: &str| {
            let value = value.trim();
            value == "0"
                || value == "none"
                || value == "transparent"
                || value.ends_with(" transparent")
        };
        let mut drawn = Vec::new();
        let mut rest = css.as_str();
        while let Some(open) = rest.find('{') {
            let selector = rest[..open].rsplit(['}', '{']).next().unwrap_or("").trim();
            let body_end = rest[open + 1..].find(['{', '}']).map(|at| open + 1 + at);
            let Some(end) = body_end else { break };
            if rest.as_bytes()[end] == b'{' {
                rest = &rest[open + 1..];
                continue;
            }
            for declaration in rest[open + 1..end].split(';') {
                let Some((property, value)) = declaration.split_once(':') else { continue };
                let property = property.trim();
                let line = match property {
                    "border-radius" | "border-collapse" | "border-spacing" => false,
                    p if p.starts_with("border") => !quiet(value),
                    "box-shadow" => !quiet(value),
                    p if p.starts_with("outline") && p != "outline-offset" => {
                        !quiet(value) && !marks.iter().any(|mark| selector.contains(mark))
                    }
                    _ => false,
                };
                if line && !lined.contains(&selector) {
                    drawn.push(format!("{selector} {{ {property}:{} }}", value.trim()));
                }
            }
            rest = &rest[end + 1..];
        }
        assert!(drawn.is_empty(), "{} decorative lines in site.css: {drawn:#?}", drawn.len());
    }
}
