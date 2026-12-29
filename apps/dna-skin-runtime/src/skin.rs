//! Portable validation for declarative skins and pages.

mod classic;
pub use classic::{as_view, left_out};

use crate::blocks::{Blocks, Fault, Placement};
use crate::commands::{Keymap, KeymapError};
use crate::view::{self, Known};
use calc_skin::{Arrangement, Bound, Page, PageNode, SkinManifest, ThemeSettings, ViewId, ViewManifest};
use dna_strand::theme::{Density, Theme};
use dna_strand::{ContrastReading, ResolvedTheme, SANCTIONED_PAIRS, ThemeError};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub enum Document {
    Skin(Box<SkinManifest>),
    Page(Page),
    Arrangement(Arrangement),
    View(Box<ViewManifest>),
}

#[derive(Debug)]
pub struct Validated {
    pub document: Document,
    pub theme: Option<Theme>,
    pub density: Option<Density>,
    /// Colours are keyed by their canonical Strand token.
    pub colours: BTreeMap<String, String>,
    pub formula_size_px: Option<f64>,
    pub contrast_pairs: usize,
}

impl Validated {
    /// A document that says nothing of its look.
    fn plain(document: Document) -> Self {
        Self {
            document,
            theme: None,
            density: None,
            colours: BTreeMap::new(),
            formula_size_px: None,
            contrast_pairs: 0,
        }
    }

    /// The validated theme colours and density as Strand declarations for one surface.
    pub fn inline_style(&self) -> Option<String> {
        let mut style = dna_strand::css::inline_style(self.theme?, self.density?);
        for (token, colour) in &self.colours {
            style.push_str(&format!("--dna-{token}:{colour};"));
        }
        if let Some(size) = self.formula_size_px {
            style.push_str(&format!("--dna-formula-font-size:{size}px;"));
        }
        Some(style)
    }
}

/// Checks a declaration against the published blocks.
pub fn validate(source: &str) -> Result<Validated, String> {
    validate_with(source, &Blocks::standard())
}

/// Checks a declaration against the blocks of the place it is for: a window that has installed more than
/// the published ones accepts pages that place them.
pub fn validate_with(source: &str, blocks: &Blocks) -> Result<Validated, String> {
    validate_in(source, Known::blocks(blocks))
}

#[derive(serde::Deserialize)]
struct Declared {
    schema: Option<serde_json::Value>,
}

/// Checks a declaration against everything known where it is for.
pub fn validate_in(source: &str, known: Known<'_>) -> Result<Validated, String> {
    fn read<T: serde::de::DeserializeOwned>(source: &str) -> Result<T, String> {
        serde_json::from_str(source).map_err(|error| error.to_string())
    }
    let schema = read::<Declared>(source)?.schema;
    match schema.as_ref().and_then(serde_json::Value::as_str) {
        Some("dna.skin/1") => validate_skin(read(source)?, source, known.blocks),
        Some("dna.page/1") => {
            let page = read(source)?;
            validate_page_in(&page, known.blocks, Placement::page())?;
            Ok(Validated::plain(Document::Page(page)))
        }
        Some("dna.arrangement/1") => {
            let arrangement = read(source)?;
            refuse(&arrangement_faults(&arrangement))?;
            Ok(Validated::plain(Document::Arrangement(arrangement)))
        }
        Some("dna.view/1") => validate_view(source, known),
        _ => Err("The schema must be dna.skin/1, dna.page/1, dna.arrangement/1 or dna.view/1".into()),
    }
}

/// Every fault on its own line, or nothing to say.
fn refuse(faults: &[impl ToString]) -> Result<(), String> {
    if faults.is_empty() {
        return Ok(());
    }
    Err(faults.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))
}

fn validate_view(source: &str, known: Known<'_>) -> Result<Validated, String> {
    view_checked(source, known).map_err(|faults| faults.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))
}

fn view_checked(source: &str, known: Known<'_>) -> Result<Validated, Vec<Fault>> {
    let view = view::parse(source).map_err(|fault| vec![fault])?;
    let mut faults = view::check(&view, known);
    let look = view.theme.as_ref().map(|theme| {
        // The base and the density are named before the colours are weighed.
        named_theme(theme)
            .map_err(|(member, reason)| (format!("theme.{member}"), reason))
            .and_then(|_| {
                let draft = theme_palette(theme, source)
                    .and_then(|draft| {
                        draft.palette.check_contrast().map_err(|error| theme_error(source, error))?;
                        Ok(draft)
                    })
                    .map_err(|reason| ("theme.overrides".to_owned(), reason))?;
                Ok(draft)
            })
    });
    let look = match look.transpose() {
        Ok(look) => look,
        Err((path, reason)) => {
            faults.push(Fault { path, reason });
            None
        }
    };
    if !faults.is_empty() {
        return Err(faults);
    }
    let document = Document::View(Box::new(view));
    Ok(match look {
        Some(draft) => draft.validated(document),
        None => Validated::plain(document),
    })
}

fn validate_skin(manifest: SkinManifest, source: &str, blocks: &Blocks) -> Result<Validated, String> {
    match skin_draft(&manifest, source, blocks) {
        Ok(draft) => Ok(draft.validated(Document::Skin(Box::new(manifest)))),
        Err(found) => Err(found.into_iter().map(|(_, said)| said).collect::<Vec<_>>().join("\n")),
    }
}

/// A skin's look once everything in it holds. Otherwise the faults of the first part that fails, each with
/// its path and with the line the Studio has always shown for it.
fn skin_draft(manifest: &SkinManifest, source: &str, blocks: &Blocks) -> Result<StyleDraft, Vec<(Fault, String)>> {
    let one = |path: &str, reason: String| vec![(Fault { path: path.into(), reason: reason.clone() }, reason)];
    if manifest.id.trim().is_empty() || manifest.name.trim().is_empty() {
        let path = if manifest.id.trim().is_empty() { "id" } else { "name" };
        return Err(one(path, "A skin needs an ID and a name".into()));
    }
    if let Some(base) = &manifest.extends
        && !matches!(base.as_str(), "dna:default" | "dna:explorer")
    {
        return Err(one("extends", format!("Unknown base skin {base}")));
    }
    let draft = theme_palette(&manifest.theme, source).map_err(|reason| one("theme", reason))?;
    draft.palette.check_contrast().map_err(|error| one("theme.overrides", theme_error(source, error)))?;
    if let Some(keys) = &manifest.keymap {
        if keys.profile != view::PROFILE {
            return Err(one("keymap.profile", format!("Unknown keymap profile {}", keys.profile)));
        }
        let errors = Keymap::skin_binding_errors(&keys.bindings);
        if !errors.is_empty() {
            return Err(errors
                .into_iter()
                .map(|(index, error)| {
                    let member = match &error {
                        KeymapError::When { .. } => "when",
                        KeymapError::UnknownCommand(_) => "command",
                        KeymapError::Chord { .. } | KeymapError::Protected(_) | KeymapError::Collision(_) => "chord",
                    };
                    let reason = keymap_error(error);
                    (Fault { path: format!("keymap.bindings[{index}].{member}"), reason: reason.clone() }, reason)
                })
                .collect());
        }
    }
    let mut commands = BTreeSet::new();
    for (index, command) in manifest.commands.iter().enumerate() {
        if !command.id.starts_with("skin.")
            || command.id.len() == "skin.".len()
            || command.label.trim().is_empty()
            || command.steps.is_empty()
            || !commands.insert(&command.id)
        {
            return Err(one(&format!("commands[{index}]"), format!("Invalid or duplicate skin command {}", command.id)));
        }
        if let Some(step) = command.steps.iter().position(|(id, _)| id.trim().is_empty() || id.starts_with("skin.")) {
            return Err(one(
                &format!("commands[{index}].steps[{step}]"),
                format!("Skin command {} must name built-in steps", command.id),
            ));
        }
    }
    for (id, page) in &manifest.pages {
        let placement = Placement {
            requires: Some(&manifest.requires.extensions),
            ..Placement::page()
        };
        if let Some(fault) = blocks.page_faults(page, placement).into_iter().next() {
            let said = format!("Page {id} · {fault}");
            return Err(vec![(Fault { path: format!("pages.{id}.{}", fault.path), reason: fault.reason }, said)]);
        }
    }
    Ok(draft)
}

/// Checks a declaration as [`validate_in`] does and says where each fault is: the path from the document's
/// root to the member at fault, in the form `pages.loan.root.children[0].bind.value`. A document that
/// cannot be read at all has one fault, at the member the reader stopped on.
pub fn faults_in(source: &str, known: Known<'_>) -> Result<Validated, Vec<Fault>> {
    fn read<T: serde::de::DeserializeOwned>(source: &str) -> Result<T, Vec<Fault>> {
        let mut reader = serde_json::Deserializer::from_str(source);
        serde_path_to_error::deserialize(&mut reader).map_err(|error| {
            let path = error.path().to_string();
            vec![Fault { path: if path == "." { String::new() } else { path }, reason: error.into_inner().to_string() }]
        })
    }
    let schema = read::<Declared>(source)?.schema;
    // A node is read by its `kind`, and a kind that is not known would be reported at the member that holds
    // the node. It is found here first, so that the fault names the `kind` itself.
    if let Ok(document) = serde_json::from_str::<serde_json::Value>(source) {
        let mut faults = Vec::new();
        if schema.as_ref().and_then(serde_json::Value::as_str) == Some("dna.page/1") {
            unknown_kinds(&document["root"], "root", &mut faults);
        } else if let Some(pages) = document.get("pages").and_then(serde_json::Value::as_object) {
            for (id, page) in pages {
                unknown_kinds(&page["root"], &format!("pages.{id}.root"), &mut faults);
            }
        }
        if !faults.is_empty() {
            return Err(faults);
        }
    }
    match schema.as_ref().and_then(serde_json::Value::as_str) {
        Some("dna.skin/1") => {
            let manifest: SkinManifest = read(source)?;
            match skin_draft(&manifest, source, known.blocks) {
                Ok(draft) => Ok(draft.validated(Document::Skin(Box::new(manifest)))),
                Err(found) => Err(found.into_iter().map(|(fault, _)| fault).collect()),
            }
        }
        Some("dna.page/1") => {
            let page: Page = read(source)?;
            let faults = known.blocks.page_faults(&page, Placement::page());
            if faults.is_empty() { Ok(Validated::plain(Document::Page(page))) } else { Err(faults) }
        }
        Some("dna.arrangement/1") => {
            let arrangement: Arrangement = read(source)?;
            let issues = arrangement_faults(&arrangement);
            if issues.is_empty() {
                return Ok(Validated::plain(Document::Arrangement(arrangement)));
            }
            Err(issues
                .iter()
                .map(|issue| {
                    let said = issue.to_string();
                    let reason = said.strip_prefix(&format!("{} · ", issue.path)).unwrap_or(&said).to_owned();
                    Fault { path: issue.path.clone(), reason }
                })
                .collect())
        }
        Some("dna.view/1") => view_checked(source, known),
        // No member is at fault when the member is not there, so the path is the document.
        _ => Err(vec![Fault {
            path: String::new(),
            reason: "The schema must be dna.skin/1, dna.page/1, dna.arrangement/1 or dna.view/1".into(),
        }]),
    }
}

/// Every node under `node` whose `kind` is a text that names no kind of node, at the path of that `kind`.
fn unknown_kinds(node: &serde_json::Value, path: &str, faults: &mut Vec<Fault>) {
    const KINDS: [&str; 6] = ["stack", "row", "grid", "section", "tabs", "part"];
    // The spellings `PageNode` still reads beside them.
    const WRITTEN_BY_OLDER: [&str; 6] = ["Stack", "Row", "Grid", "Section", "Tabs", "Part"];
    let Some(members) = node.as_object() else { return };
    if let Some(kind) = members.get("kind").and_then(serde_json::Value::as_str)
        && !KINDS.contains(&kind)
        && !WRITTEN_BY_OLDER.contains(&kind)
    {
        faults.push(Fault {
            path: format!("{path}.kind"),
            reason: format!("There is no node of kind {kind}: a node is a {}", KINDS.join(", ")),
        });
        return;
    }
    for (index, child) in members.get("children").and_then(serde_json::Value::as_array).into_iter().flatten().enumerate() {
        unknown_kinds(child, &format!("{path}.children[{index}]"), faults);
    }
    for (index, tab) in members.get("tabs").and_then(serde_json::Value::as_array).into_iter().flatten().enumerate() {
        unknown_kinds(&tab["body"], &format!("{path}.tabs[{index}].body"), faults);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeReview {
    pub theme: Theme,
    pub contrast: Vec<ContrastReading>,
}

/// The Studio's live contrast results, including failing pairs from the draft.
pub fn review_theme(source: &str) -> Result<ThemeReview, String> {
    let manifest: SkinManifest = serde_json::from_str(source).map_err(|error| error.to_string())?;
    let draft = theme_palette(&manifest.theme, source)?;
    Ok(ThemeReview {
        theme: draft.theme,
        contrast: draft.palette.contrast_readings().collect(),
    })
}

/// Suggest a draft-only repair for text colours, when the full contrast review passes.
pub fn accessible_draft(source: &str) -> Option<String> {
    let manifest: SkinManifest = serde_json::from_str(source).ok()?;
    let draft = theme_palette(&manifest.theme, source).ok()?;
    let failing: BTreeSet<&str> = draft.palette.contrast_readings()
        .filter(|reading| !reading.passes())
        .map(|reading| reading.foreground)
        .collect();
    if failing.is_empty() {
        return None;
    }
    let base = dna_strand::resolve_draft(draft.theme, std::iter::empty()).ok()?;
    let mut revised: serde_json::Value = serde_json::from_str(source).ok()?;
    for token in failing {
        if !matches!(token, "ink" | "ink-2" | "ink-3" | "chrome-ink" | "chrome-ink-2" | "accent-ink") {
            return None;
        }
        let candidate = [draft.palette.colour("ink"), base.colour("ink"), base.colour("chrome-ink")]
            .into_iter()
            .flatten()
            .find(|&foreground| SANCTIONED_PAIRS.iter().filter(|pair| {
                pair.theme == draft.theme && pair.fg == token
            }).all(|pair| {
                draft.palette.colour(pair.bg).is_some_and(|background| {
                    dna_strand::contrast_ratio(foreground, background) >= pair.min_ratio
                })
            }))?;
        let authored = if token == "ink-2" && manifest.theme.overrides.contains_key("ink.secondary") {
            "ink.secondary"
        } else {
            token
        };
        revised["theme"]["overrides"][authored] = serde_json::Value::String(candidate.to_hex());
    }
    let proposed = serde_json::to_string_pretty(&revised).ok()?;
    validate(&proposed).ok()?;
    Some(proposed)
}

struct StyleDraft {
    theme: Theme,
    density: Density,
    colours: BTreeMap<String, String>,
    formula_size_px: Option<f64>,
    palette: ResolvedTheme,
}

impl StyleDraft {
    fn validated(self, document: Document) -> Validated {
        Validated {
            document,
            theme: Some(self.theme),
            density: Some(self.density),
            colours: self.colours,
            formula_size_px: self.formula_size_px,
            contrast_pairs: SANCTIONED_PAIRS.iter().filter(|pair| pair.theme == self.theme).count(),
        }
    }
}

/// The theme and density the settings name, or the member that names neither and why.
fn named_theme(settings: &ThemeSettings) -> Result<(Theme, Density), (&'static str, String)> {
    let theme = Theme::ALL
        .into_iter()
        .find(|theme| theme.id() == settings.base)
        .ok_or_else(|| ("base", format!("Unknown theme {}", settings.base)))?;
    let density = Density::ALL
        .into_iter()
        .find(|density| density.id() == settings.density)
        .ok_or_else(|| ("density", format!("Unknown density {}", settings.density)))?;
    Ok((theme, density))
}

fn theme_palette(settings: &ThemeSettings, source: &str) -> Result<StyleDraft, String> {
    let (theme, density) = named_theme(settings).map_err(|(_, reason)| reason)?;
    let mut colours = BTreeMap::new();
    let mut formula_size_px = None;
    for (key, value) in &settings.overrides {
        let token = match key.as_str() {
            "ink.secondary" => "ink-2",
            "surface.panel" => "paper-2",
            "formula.font.size" => {
                let size: f64 = value
                    .strip_suffix("px")
                    .and_then(|value| value.parse().ok())
                    .filter(|size| (10.0..=32.0).contains(size))
                    .ok_or_else(|| at_override(source, key, "Formula font size must be 10–32 px".into()))?;
                formula_size_px = Some(size);
                continue;
            }
            "bg" | "paper" | "paper-2" | "ink" | "ink-2" | "ink-3" | "line" | "line-soft"
            | "chrome" | "chrome-2" | "chrome-ink" | "chrome-ink-2" | "accent" | "accent-ink"
            | "accent-soft" => key,
            _ => return Err(at_override(source, key, format!("The token {key} cannot be changed by a skin"))),
        };
        if colours.insert(token.to_owned(), value.clone()).is_some() {
            return Err(at_override(source, key, format!("Two overrides name the Strand token {token}")));
        }
    }
    let palette = dna_strand::resolve_draft(
        theme,
        colours
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    )
    .map_err(|error| theme_error(source, error))?;
    for (key, value) in &mut colours {
        *value = palette
            .colour(key)
            .expect("a resolved override has a colour")
            .to_hex();
    }
    Ok(StyleDraft {
        theme,
        density,
        colours,
        formula_size_px,
        palette,
    })
}

/// The key offset and remaining value source for a member of the JSON object.
fn member<'a>(source: &'a str, name: &str) -> Option<(usize, &'a str)> {
    let mut rest = source.trim_start().strip_prefix('{')?;
    let mut last = None;
    loop {
        rest = rest.trim_start();
        if rest.starts_with('}') {
            return last;
        }
        let key_offset = source.len() - rest.len();
        let mut read = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let key = read.next()?.ok()?;
        let value = rest[read.byte_offset()..].trim_start().strip_prefix(':')?.trim_start();
        if key == name {
            last = Some((key_offset, value));
        }
        let mut read = serde_json::Deserializer::from_str(value).into_iter::<serde_json::Value>();
        read.next()?.ok()?;
        rest = value[read.byte_offset()..].trim_start();
        if rest.starts_with('}') {
            return last;
        }
        rest = rest.strip_prefix(',')?;
    }
}

fn token_line(source: &str, token: &str) -> Option<usize> {
    let (_, theme) = member(source, "theme")?;
    let (_, overrides) = member(theme, "overrides")?;
    let property = match token {
        "ink-2" => member(overrides, "ink-2").or_else(|| member(overrides, "ink.secondary")),
        "paper-2" => member(overrides, "paper-2").or_else(|| member(overrides, "surface.panel")),
        key => member(overrides, key),
    };
    let (offset, _) = property?;
    let start = source.len() - overrides.len() + offset;
    Some(source[..start].bytes().filter(|&byte| byte == b'\n').count() + 1)
}

fn on_line(line: Option<usize>, message: String) -> String {
    match line {
        Some(line) => format!("Line {line} · {message}"),
        None => message,
    }
}

fn at_override(source: &str, token: &str, message: String) -> String {
    on_line(token_line(source, token), message)
}

fn theme_error(source: &str, error: ThemeError) -> String {
    match error {
        ThemeError::Contrast {
            foreground,
            background,
            ratio,
            minimum,
        } => {
            on_line(
                token_line(source, foreground).or_else(|| token_line(source, background)),
                format!(
                    "{foreground} on {background} has {ratio:.4}:1 contrast, minimum {minimum:.1}:1"
                ),
            )
        }
        ThemeError::InvalidColour { token, value } => {
            at_override(source, token.as_str(), format!("{token} needs an sRGB hex colour, received {value}"))
        }
        ThemeError::UnknownToken(token) | ThemeError::FixedToken(token) => {
            at_override(source, token.as_str(), format!("The token {token} cannot be changed"))
        }
    }
}

/// Describe a keymap validation diagnostic for the CLI and Studio.
pub fn keymap_error(error: KeymapError) -> String {
    match error {
        KeymapError::Protected(chord) => format!("{chord} is reserved"),
        KeymapError::Collision(chord) => format!("Overlapping skin bindings for {chord}"),
        KeymapError::Chord { chord, reason } => format!("{chord} · {reason}"),
        KeymapError::When { when, reason } => format!("{when} · {reason}"),
        KeymapError::UnknownCommand(command) => format!("Unknown command {command}"),
    }
}

/// Checks the structure of a typed Page declaration.
/// Checks a page that stands alone against the published blocks. The message is the first fault, with
/// the path to it.
pub fn validate_page(page: &Page) -> Result<(), String> {
    validate_page_in(page, &Blocks::standard(), Placement::page())
}

/// Checks a page against the given blocks where it is being placed. The command line and the page both
/// come through here, so they refuse the same document for the same reason.
pub fn validate_page_in(page: &Page, blocks: &Blocks, placement: Placement<'_>) -> Result<(), String> {
    match blocks.page_faults(page, placement).first() {
        Some(fault) => Err(fault.to_string()),
        None => Ok(()),
    }
}

/// Every binding of the document that the workbook behind `port` does not hold, in reading order, each with
/// what to change. A host says the same of every binding that fails; this says whether the anchor is absent
/// or stands for another source.
pub fn unbound(document: &Document, port: &dyn calc_skin::WorkbookPort) -> Result<Vec<Fault>, calc_skin::Refusal> {
    use calc_skin::query::{self, Query};
    let budget = crate::client::PAGE_BUDGET;
    let held = port.ask(query::ViewPartOf.request(), budget).and_then(query::ViewPartOf::decode)?.body.anchors;
    let mut faults = Vec::new();
    for (at, bound) in bindings(document) {
        let anchor = serde_json::to_value(bound.anchor).ok().and_then(|id| id.as_str().map(str::to_owned)).unwrap_or_default();
        let request = query::ResolveBound { bound: bound.clone() };
        let reason = match port.ask(request.request(), budget).and_then(query::ResolveBound::decode) {
            Ok(resolved) if matches!(resolved.coverage, calc_skin::Coverage::Partial { .. }) => "source resolution was incomplete".to_owned(),
            Ok(_) => continue,
            Err(_) if held.iter().all(|known| known.id != bound.anchor) => format!(
                "the workbook has no anchor {anchor}. `dnacalc skin bind <book> {} --out <file>` binds the address and prints the pair to write",
                bound.address
            ),
            Err(reason) => format!(
                "anchor {anchor} is in the workbook and is not this address ({}). `dnacalc skin anchors <book>` lists each anchor with its address",
                crate::client::refusal_text(reason)
            ),
        };
        faults.push(Fault { path: at, reason: format!("{}: {reason}", bound.address) });
    }
    Ok(faults)
}

/// Every source the document's parts and blocks are bound to, with the path of each.
pub fn bindings(document: &Document) -> Vec<(String, &Bound)> {
    let mut bindings = Vec::new();
    match document {
        Document::Skin(manifest) => {
            for (id, page) in &manifest.pages {
                collect_bindings(page, &format!("pages.{id}."), &mut bindings);
            }
        }
        Document::Page(page) => collect_bindings(page, "", &mut bindings),
        Document::Arrangement(_) => {}
        Document::View(view) => {
            for (path, block) in view.blocks() {
                bindings.extend(block.bind.iter().map(|(slot, bound)| (format!("{path}.bind.{slot}"), bound)));
            }
            for (id, page) in &view.pages {
                collect_bindings(page, &format!("pages.{id}."), &mut bindings);
            }
        }
    }
    bindings
}

fn collect_bindings<'a>(page: &'a Page, prefix: &str, out: &mut Vec<(String, &'a Bound)>) {
    crate::blocks::walk(&page.root, &format!("{prefix}root"), &mut |path, node| {
        if let PageNode::Part { bind, .. } = node {
            out.extend(bind.iter().map(|(slot, bound)| (format!("{path}.bind.{slot}"), bound)));
        }
    });
}

/// One stage an installation has registered, in its stable installation order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledStage {
    pub id: ViewId,
    /// An installed Custom view (`dna.view/1`), which `include_installed` appends.
    pub custom: bool,
    /// Whether it can be mounted now. A view whose extension is missing is registered and not usable.
    pub usable: bool,
}

/// What an arrangement is checked and resolved against. The host supplies it: no document can.
#[derive(Clone, Copy, Debug)]
pub struct Installation<'a> {
    pub stages: &'a [InstalledStage],
    /// The registered dock commands.
    pub tools: &'a [&'a str],
    /// The installation holds its arrangement: the person cannot leave or amend it.
    pub locked: bool,
}

/// What is wrong with an arrangement, by the JSON path of the member at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrangementIssue {
    pub path: String,
    pub fault: ArrangementFault,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrangementFault {
    /// `id` is not a lowercase slug.
    BadId,
    BlankName,
    /// `views` is empty.
    NoViews,
    /// The view or tool is listed already, at this index.
    Duplicate { id: String, first_at: usize },
    /// `first` is not one of `views`.
    FirstNotListed { first: String },
    /// A dock command is listed as a stage.
    ToolAsStage { id: String },
    /// A stage is listed as a tool.
    StageAsTool { id: String },
    /// Nothing registered has this ID.
    UnknownView { id: String },
    UnknownTool { id: String },
    /// Registered, and it cannot be mounted now.
    Unusable { id: String },
    /// `first` cannot open, so the window opens on `used`.
    FirstReplaced { first: String, used: String },
    /// `first` cannot open and the arrangement allows no other view.
    FirstPinned { first: String },
    /// No listed view can open. `recovered` is the view opened in their place, when the installation allows one.
    NothingUsable { recovered: Option<String> },
}

impl std::fmt::Display for ArrangementIssue {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use ArrangementFault::*;
        write!(out, "{} · ", self.path)?;
        match &self.fault {
            BadId => write!(out, "The ID must be lowercase letters and digits, joined by single hyphens or dots"),
            BlankName => write!(out, "An arrangement needs a name"),
            NoViews => write!(out, "An arrangement needs at least one view"),
            Duplicate { id, first_at } => write!(out, "{id} is already listed at index {first_at}"),
            FirstNotListed { first } => write!(out, "{first} is not one of the views"),
            ToolAsStage { id } => write!(out, "{id} is a tool and cannot be a view: list it under tools"),
            StageAsTool { id } => write!(out, "{id} is a view and cannot be a tool: list it under views"),
            UnknownView { id } => write!(out, "No installed view is called {id}"),
            UnknownTool { id } => write!(out, "No installed tool is called {id}"),
            Unusable { id } => write!(out, "{id} is installed and cannot open now"),
            FirstReplaced { first, used } => write!(out, "{first} cannot open, so the window opens on {used}"),
            FirstPinned { first } => write!(out, "{first} cannot open and the arrangement allows no other view"),
            NothingUsable { recovered: Some(view) } => write!(out, "None of the views can open, so the window opens on {view}"),
            NothingUsable { recovered: None } => write!(out, "None of the views can open"),
        }
    }
}

fn issue(path: impl Into<String>, fault: ArrangementFault) -> ArrangementIssue {
    ArrangementIssue { path: path.into(), fault }
}

/// Lowercase letters and digits in runs joined by single `-` or `.`, at most 64 bytes.
pub(crate) fn is_slug(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.split(['-', '.']).all(|run| !run.is_empty() && run.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()))
}

/// What can be said of the document alone: its ID and name, an empty or repeated list, and a `first` that
/// is not listed. Every fault is reported, in document order.
pub fn arrangement_faults(arrangement: &Arrangement) -> Vec<ArrangementIssue> {
    let mut issues = Vec::new();
    if !is_slug(&arrangement.id) {
        issues.push(issue("id", ArrangementFault::BadId));
    }
    if arrangement.name.trim().is_empty() {
        issues.push(issue("name", ArrangementFault::BlankName));
    }
    if arrangement.views.is_empty() {
        issues.push(issue("views", ArrangementFault::NoViews));
    }
    let views: Vec<&str> = arrangement.views.iter().map(|view| view.0.as_str()).collect();
    let tools: Vec<&str> = arrangement.tools.iter().map(String::as_str).collect();
    for (member, list) in [("views", &views), ("tools", &tools)] {
        for (index, id) in list.iter().enumerate() {
            if let Some(first_at) = list[..index].iter().position(|earlier| earlier == id) {
                issues.push(issue(format!("{member}[{index}]"), ArrangementFault::Duplicate { id: (*id).into(), first_at }));
            }
        }
    }
    if !views.is_empty() && !views.contains(&arrangement.first.0.as_str()) {
        issues.push(issue("first", ArrangementFault::FirstNotListed { first: arrangement.first.0.clone() }));
    }
    issues
}

/// The check made before an arrangement is saved: the document's own faults, and every reference that names
/// nothing installed or names a thing of the other kind. A view that is installed and cannot open now may be
/// saved; it is reported when the arrangement is resolved.
pub fn check_arrangement(arrangement: &Arrangement, installation: &Installation) -> Result<(), Vec<ArrangementIssue>> {
    let mut issues = arrangement_faults(arrangement);
    let stage = |id: &str| installation.stages.iter().any(|stage| stage.id.0 == id);
    let tool = |id: &str| installation.tools.contains(&id);
    for (index, view) in arrangement.views.iter().enumerate() {
        let id = view.0.clone();
        if !stage(&id) {
            let fault = if tool(&id) { ArrangementFault::ToolAsStage { id } } else { ArrangementFault::UnknownView { id } };
            issues.push(issue(format!("views[{index}]"), fault));
        }
    }
    for (index, id) in arrangement.tools.iter().enumerate() {
        if !tool(id) {
            let id = id.clone();
            let fault = if stage(&id) { ArrangementFault::StageAsTool { id } } else { ArrangementFault::UnknownTool { id } };
            issues.push(issue(format!("tools[{index}]"), fault));
        }
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

/// One view of a resolved arrangement. A view that cannot open keeps its place, so the reference can be repaired.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrangedView {
    pub id: ViewId,
    pub usable: bool,
}

/// An arrangement as one installation can show it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedArrangement {
    /// The arrangement's views, then the installed Custom views it includes, then a recovered view if one
    /// had to be added.
    pub entries: Vec<ArrangedView>,
    /// The stage a window opens on. `None` when nothing may open: the shell shows the issues instead.
    pub first: Option<ViewId>,
    /// The tools that are installed, in the arrangement's order.
    pub tools: Vec<String>,
    /// The person can move between the usable entries.
    pub can_switch: bool,
    /// The person can change the arrangement from this window.
    pub can_configure: bool,
    pub locked: bool,
    /// A route back to arranging stays reachable whatever the document says: true unless the installation is
    /// locked. A personal document cannot switch this off.
    pub recovery: bool,
    pub issues: Vec<ArrangementIssue>,
}

impl ResolvedArrangement {
    /// The stages a window may mount: every usable entry when the person can switch, otherwise `first` alone.
    pub fn stages(&self) -> impl Iterator<Item = &ViewId> {
        self.entries
            .iter()
            .filter(|entry| entry.usable && (self.can_switch || Some(&entry.id) == self.first.as_ref()))
            .map(|entry| &entry.id)
    }
}

/// The view made from the Retro starter. An arrangement that takes in every installed view puts it directly
/// after Classic; an arrangement that names it keeps the place it gives it.
pub const RETRO_VIEW: &str = "custom.retro";
/// The views that came with DNA Calc and stand directly after the grid, in this order.
const AFTER_GRID: [&str; 3] = [RETRO_VIEW, "board", "what-if"];

/// Resolve an arrangement against what is installed now. It never fails: what cannot be shown is reported in
/// `issues` and keeps its place in `entries`.
///
/// When `first` cannot open, the first usable entry opens instead if the person could have reached it anyway
/// (switching is on) or the installation is unlocked. A locked arrangement without switching stays pinned and
/// opens nothing. When no entry can open, an unlocked installation opens Classic, or failing that its first
/// usable built-in view, and offers configuring; a locked one opens nothing.
pub fn resolve_arrangement(arrangement: &Arrangement, installation: &Installation) -> ResolvedArrangement {
    let mut issues = arrangement_faults(arrangement);
    let installed = |id: &str| installation.stages.iter().find(|stage| stage.id.0 == id);
    let mut entries: Vec<ArrangedView> = Vec::new();
    for (index, view) in arrangement.views.iter().enumerate() {
        if entries.iter().any(|entry| entry.id == *view) {
            continue;
        }
        let id = view.0.clone();
        let fault = match installed(&id) {
            Some(stage) if stage.usable => None,
            Some(_) => Some(ArrangementFault::Unusable { id }),
            None if installation.tools.contains(&id.as_str()) => Some(ArrangementFault::ToolAsStage { id }),
            None => Some(ArrangementFault::UnknownView { id }),
        };
        entries.push(ArrangedView { id: view.clone(), usable: fault.is_none() });
        issues.extend(fault.map(|fault| issue(format!("views[{index}]"), fault)));
    }
    if arrangement.include_installed {
        for stage in installation.stages.iter().filter(|stage| stage.custom) {
            if entries.iter().any(|entry| entry.id == stage.id) {
                continue;
            }
            // Retro is a look of the Grid, so it does not come by itself where the Grid is not.
            let no_grid = !entries.iter().any(|entry| entry.id.0 == Arrangement::CLASSIC);
            if stage.id.0 == RETRO_VIEW && no_grid {
                continue;
            }
            let entry = ArrangedView { id: stage.id.clone(), usable: stage.usable };
            // Retro is the grid with the older bars, so it stands with the grid and not at the end. The Board
            // comes with DNA Calc too and stands after the two grids, before a person's own views.
            let rank = AFTER_GRID.iter().position(|id| *id == stage.id.0);
            let grid = entries.iter().position(|entry| entry.id.0 == Arrangement::CLASSIC);
            match rank.zip(grid) {
                Some((rank, grid)) => {
                    let before = entries.iter().filter(|entry| AFTER_GRID[..rank].contains(&entry.id.0.as_str())).count();
                    entries.insert((grid + 1 + before).min(entries.len()), entry);
                }
                None => entries.push(entry),
            }
        }
    }
    let mut tools: Vec<String> = Vec::new();
    for (index, id) in arrangement.tools.iter().enumerate() {
        if tools.contains(id) {
            continue;
        }
        if installation.tools.contains(&id.as_str()) {
            tools.push(id.clone());
        } else {
            let id = id.clone();
            let fault = if installed(&id).is_some() { ArrangementFault::StageAsTool { id } } else { ArrangementFault::UnknownTool { id } };
            issues.push(issue(format!("tools[{index}]"), fault));
        }
    }

    let usable = |entries: &[ArrangedView], id: &ViewId| entries.iter().any(|entry| entry.usable && entry.id == *id);
    let mut can_configure = arrangement.configure;
    let first = if usable(&entries, &arrangement.first) {
        Some(arrangement.first.clone())
    } else if let Some(other) = entries.iter().find(|entry| entry.usable).map(|entry| entry.id.clone()) {
        if arrangement.switch || !installation.locked {
            issues.push(issue("first", ArrangementFault::FirstReplaced { first: arrangement.first.0.clone(), used: other.0.clone() }));
            Some(other)
        } else {
            issues.push(issue("first", ArrangementFault::FirstPinned { first: arrangement.first.0.clone() }));
            None
        }
    } else {
        let recovered = (!installation.locked)
            .then(|| {
                let open = |stage: &&InstalledStage| stage.usable && !stage.custom;
                let classic = installation.stages.iter().filter(open).find(|stage| stage.id.0 == Arrangement::CLASSIC);
                classic.or_else(|| installation.stages.iter().find(open)).map(|stage| stage.id.clone())
            })
            .flatten();
        issues.push(issue("views", ArrangementFault::NothingUsable { recovered: recovered.as_ref().map(|id| id.0.clone()) }));
        if let Some(view) = &recovered {
            entries.push(ArrangedView { id: view.clone(), usable: true });
            can_configure = true;
        }
        recovered
    };
    let open = entries.iter().filter(|entry| entry.usable).count();
    ResolvedArrangement {
        can_switch: arrangement.switch && first.is_some() && open > 1,
        can_configure,
        first,
        entries,
        tools,
        locked: installation.locked,
        recovery: !installation.locked,
        issues,
    }
}

#[cfg(test)]
mod tests {
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn studio_identifies_the_authored_token_and_suggests_a_checked_draft() {
        let source = r##"{
          "schema": "dna.skin/1",
          "id": "audit",
          "name": "Audit",
          "theme": {
            "base": "cockpit-dark",
            "density": "working",
            "overrides": {
              "\u0069nk.secondary": "#7D97A0",
              "surface.panel": "#22343C"
            }
          },
          "views": { "other": { "ink.secondary": "kept" } }
        }"##;
        let reason = super::validate(source).unwrap_err();
        assert!(reason.starts_with("Line 9 · "), "{reason}");
        assert!(reason.contains("4.1899:1"), "{reason}");
        let repaired = super::accessible_draft(source).expect("a checked draft repair");
        super::validate(&repaired).unwrap();
        let repaired: serde_json::Value = serde_json::from_str(&repaired).unwrap();
        assert_ne!(repaired["theme"]["overrides"]["ink.secondary"], "#7D97A0");
        assert_eq!(repaired["views"]["other"]["ink.secondary"], "kept");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn theme_review_reports_every_pair_and_retains_the_blocking_measurement() {
        let manifest = serde_json::json!({
            "schema": "dna.skin/1",
            "id": "audit",
            "name": "Calm audit",
            "theme": {
                "base": "cockpit-dark",
                "density": "working",
                "overrides": { "ink.secondary": "#7D97A0", "surface.panel": "#22343C" }
            }
        });
        let review = super::review_theme(&manifest.to_string()).unwrap();
        assert_eq!(review.contrast.len(), 61);
        let failed: Vec<_> = review
            .contrast
            .iter()
            .filter(|pair| !pair.passes())
            .collect();
        assert_eq!(failed.len(), 2);
        for pair in failed {
            assert_eq!(pair.minimum, 4.5);
            assert_eq!(pair.background, "paper-2");
            assert!((4.1898..4.1900).contains(&pair.ratio), "{pair:?}");
        }
        let mut corrected = manifest;
        corrected["theme"]["overrides"]["ink.secondary"] = serde_json::json!("#A4B8C2");
        corrected["theme"]["overrides"]["ink-3"] = serde_json::json!("#A4B8C2");
        let source = corrected.to_string();
        assert!(
            super::review_theme(&source)
                .unwrap()
                .contrast
                .into_iter()
                .all(|pair| pair.passes())
        );
        assert!(super::validate(&source).is_ok());
    }

    use super::*;

    fn stage(id: &str, custom: bool, usable: bool) -> InstalledStage {
        InstalledStage { id: ViewId(id.into()), custom, usable }
    }

    /// The built-in views, then two installed Custom views, in installation order.
    fn installed() -> Vec<InstalledStage> {
        let mut stages: Vec<_> = Arrangement::BUILT_IN.iter().map(|id| stage(id, false, true)).collect();
        stages.extend([stage("custom.ledger", true, true), stage("custom.audit", true, true)]);
        stages
    }

    /// dc-1vsn6.5 item 3.
    #[test]
    fn dc_1vsn6_5__a_node_of_no_known_kind_is_refused_at_its_kind() {
        let blocks = crate::blocks::Blocks::standard();
        let known = crate::view::Known::blocks(&blocks);
        let page = |kind: &str| {
            format!(r#"{{"schema":"dna.page/1","title":"T","root":{{"kind":"stack","children":[{{"kind":"tabs","tabs":[{{"label":"A","body":{{"kind":"{kind}","children":[]}}}}]}}]}}}}"#)
        };
        let faults = faults_in(&page("carousel"), known).unwrap_err();
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].path, "root.children[0].tabs[0].body.kind");
        assert!(faults[0].reason.contains("carousel") && faults[0].reason.contains("stack, row, grid, section, tabs, part"), "{}", faults[0].reason);
        // Every spelling the reader takes passes, and an empty kind is refused without a panic.
        for kind in ["row", "Row", "stack", "Section"] {
            let read = faults_in(&page(kind), known);
            assert!(read.as_ref().err().is_none_or(|faults| faults.iter().all(|fault| !fault.path.ends_with(".kind"))), "{kind}: {read:?}");
        }
        assert_eq!(faults_in(&page(""), known).unwrap_err()[0].path, "root.children[0].tabs[0].body.kind");
        // A page inside a skin is named under pages.
        let skin = r#"{"schema":"dna.skin/1","id":"s","name":"S","pages":{"home":{"schema":"dna.page/1","title":"T","root":{"kind":"deck"}}}}"#;
        assert_eq!(faults_in(skin, known).unwrap_err()[0].path, "pages.home.root.kind");
    }

    const TOOLS: &[&str] = &["explorer.dock"];

    fn ids(views: &[&str]) -> Vec<ViewId> {
        views.iter().map(|id| ViewId((*id).into())).collect()
    }

    fn open(resolved: &ResolvedArrangement) -> Vec<&str> {
        resolved.stages().map(|id| id.0.as_str()).collect()
    }

    fn arrangement(source: &str) -> Result<Arrangement, String> {
        validate(source).map(|valid| match valid.document {
            Document::Arrangement(arrangement) => arrangement,
            other => panic!("expected an arrangement, got {other:?}"),
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_qalo9__every_preset_round_trips_and_resolves_to_its_stages() {
        let stages = installed();
        let unlocked = Installation { stages: &stages, tools: TOOLS, locked: false };
        let cases: Vec<(Arrangement, Vec<&str>, Option<&str>, Vec<&str>, bool, bool)> = vec![
            (
                Arrangement::default_preset(),
                vec!["classic", "notebook", "map", "app", "forms", "custom.ledger", "custom.audit"],
                Some("classic"),
                vec!["explorer.dock"],
                true,
                true,
            ),
            (Arrangement::classic_only(), vec!["classic"], Some("classic"), vec![], false, false),
            (Arrangement::app_only(), vec!["app"], Some("app"), vec![], false, false),
            (
                Arrangement::chosen(ids(&["inspector", "classic"]), ViewId("inspector".into())),
                vec!["inspector", "classic"],
                Some("inspector"),
                vec![],
                true,
                true,
            ),
            (
                Arrangement::chosen(ids(&["custom.ledger"]), ViewId("custom.ledger".into())),
                vec!["custom.ledger"],
                Some("custom.ledger"),
                vec![],
                false,
                true,
            ),
        ];
        for (preset, stages_open, first, tools, can_switch, can_configure) in cases {
            let source = serde_json::to_string_pretty(&preset).unwrap();
            assert_eq!(arrangement(&source).as_ref(), Ok(&preset), "{source}");
            assert_eq!(check_arrangement(&preset, &unlocked), Ok(()), "{}", preset.id);
            let resolved = resolve_arrangement(&preset, &unlocked);
            assert_eq!(open(&resolved), stages_open, "{}", preset.id);
            assert_eq!(resolved.first.as_ref().map(|id| id.0.as_str()), first);
            assert_eq!(resolved.tools, tools);
            assert_eq!((resolved.can_switch, resolved.can_configure), (can_switch, can_configure), "{}", preset.id);
            assert_eq!((resolved.locked, resolved.recovery, resolved.issues.len()), (false, true, 0));
        }

        // The plan's own example, with the members a preset leaves out when empty.
        let accounts = arrangement(
            r#"{ "schema": "dna.arrangement/1", "id": "accounts", "name": "Accounts",
                 "views": ["classic", "custom.ledger", "app"], "first": "custom.ledger",
                 "switch": true, "configure": true, "tools": ["explorer.dock"] }"#,
        )
        .unwrap();
        assert!(!accounts.include_installed);
        let resolved = resolve_arrangement(&accounts, &unlocked);
        assert_eq!((open(&resolved), resolved.first.clone()), (vec!["classic", "custom.ledger", "app"], Some(ViewId("custom.ledger".into()))));
        // Classic only and App only write neither optional member.
        let written = serde_json::to_value(Arrangement::app_only()).unwrap();
        assert!(written.get("tools").is_none() && written.get("include_installed").is_none(), "{written}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_qalo9__default_appends_each_installed_custom_view_once_and_reordering_keeps_identity() {
        let mut stages = installed();
        let default = Arrangement::default_preset();
        // A default that already names one Custom view does not list it twice.
        let mut named = default.clone();
        named.views.insert(1, ViewId("custom.audit".into()));
        let unlocked = Installation { stages: &stages, tools: TOOLS, locked: false };
        let resolved = resolve_arrangement(&named, &unlocked);
        assert_eq!(open(&resolved), ["classic", "custom.audit", "notebook", "map", "app", "forms", "custom.ledger"]);

        // Installing another view appends it, after the ones installed before it.
        stages.push(stage("custom.zeta", true, true));
        let unlocked = Installation { stages: &stages, tools: TOOLS, locked: false };
        let resolved = resolve_arrangement(&default, &unlocked);
        assert_eq!(open(&resolved)[5..], ["custom.ledger", "custom.audit", "custom.zeta"]);
        assert_eq!(resolved.entries.iter().filter(|entry| entry.id.0 == "custom.zeta").count(), 1);
        // Retro goes with the grid, wherever Classic stands, and does not come by itself without it.
        stages.push(stage(RETRO_VIEW, true, true));
        let unlocked = Installation { stages: &stages, tools: TOOLS, locked: false };
        assert_eq!(open(&resolve_arrangement(&default, &unlocked))[..3], ["classic", RETRO_VIEW, "notebook"]);
        let app_first = Arrangement { include_installed: true, ..Arrangement::chosen(ids(&["app", "classic", "map"]), ViewId("app".into())) };
        assert_eq!(open(&resolve_arrangement(&app_first, &unlocked))[..4], ["app", "classic", RETRO_VIEW, "map"]);
        let no_grid = Arrangement { include_installed: true, ..Arrangement::chosen(ids(&["app", "map"]), ViewId("app".into())) };
        assert!(!open(&resolve_arrangement(&no_grid, &unlocked)).contains(&RETRO_VIEW));
        // An arrangement that names Retro keeps its own place for it.
        let named_last = Arrangement::chosen(ids(&["classic", "app", RETRO_VIEW]), ViewId("classic".into()));
        assert_eq!(open(&resolve_arrangement(&named_last, &unlocked)), ["classic", "app", RETRO_VIEW]);
        // Without `include_installed` it stays out.
        let chosen = Arrangement::chosen(ids(&["classic", "custom.ledger"]), ViewId("classic".into()));
        assert_eq!(open(&resolve_arrangement(&chosen, &unlocked)), ["classic", "custom.ledger"]);

        // A new order and a new name are the same arrangement.
        let reordered = chosen.reordered(ids(&["custom.ledger", "classic"])).unwrap();
        let renamed = Arrangement { name: "Ledger first".into(), ..reordered.clone() };
        assert_eq!((reordered.id.as_str(), renamed.id.as_str(), &reordered.first), ("chosen", "chosen", &chosen.first));
        assert_eq!(arrangement(&serde_json::to_string(&renamed).unwrap()), Ok(renamed.clone()));
        let resolved = resolve_arrangement(&renamed, &unlocked);
        assert_eq!((open(&resolved), resolved.first.clone()), (vec!["custom.ledger", "classic"], Some(ViewId("classic".into()))));
        // Reordering neither adds nor drops a view.
        assert_eq!(chosen.reordered(ids(&["classic"])), None);
        assert_eq!(chosen.reordered(ids(&["classic", "map"])), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_qalo9__a_bad_document_is_told_where_and_why() {
        let document = |members: &str| format!(r#"{{ "schema": "dna.arrangement/1", "id": "accounts", "name": "Accounts", {members} }}"#);
        let cases = [
            (
                r#""views": [], "first": "classic", "switch": true, "configure": true"#,
                "views · An arrangement needs at least one view",
            ),
            (
                r#""views": ["classic", "map", "classic"], "first": "classic", "switch": true, "configure": true"#,
                "views[2] · classic is already listed at index 0",
            ),
            (
                r#""views": ["classic", "map"], "first": "notebook", "switch": true, "configure": true"#,
                "first · notebook is not one of the views",
            ),
            (
                r#""views": ["classic"], "first": "classic", "switch": true, "configure": true, "tools": ["explorer.dock", "explorer.dock"]"#,
                "tools[1] · explorer.dock is already listed at index 0",
            ),
        ];
        for (members, expected) in cases {
            assert_eq!(arrangement(&document(members)).unwrap_err(), expected);
        }
        // Each required member is required, and a member written twice is refused.
        for (members, expected) in [
            (r#""views": ["classic"], "switch": true, "configure": true"#, "missing field `first`"),
            (r#""views": ["classic"], "first": "classic", "configure": true"#, "missing field `switch`"),
            (r#""views": ["classic"], "first": "classic", "switch": true"#, "missing field `configure`"),
            (r#""first": "classic", "switch": true, "configure": true"#, "missing field `views`"),
            (
                r#""views": ["classic"], "views": ["map"], "first": "classic", "switch": true, "configure": true"#,
                "duplicate field `views`",
            ),
            (r#""views": ["classic"], "first": "classic", "switch": "yes", "configure": true"#, "invalid type"),
        ] {
            let reason = arrangement(&document(members)).unwrap_err();
            assert!(reason.contains(expected), "{reason}");
        }
        // The ID and the name, and every fault at once.
        let both = arrangement(r#"{ "schema": "dna.arrangement/1", "id": "My Accounts", "name": " ", "views": [], "first": "x", "switch": true, "configure": true }"#);
        assert_eq!(
            both.unwrap_err(),
            "id · The ID must be lowercase letters and digits, joined by single hyphens or dots\n\
             name · An arrangement needs a name\n\
             views · An arrangement needs at least one view"
        );
        for id in ["", "-a", "a--b", "a.", "Accounts", "a b", &"a".repeat(65)] {
            assert!(!is_slug(id), "{id}");
        }
        for id in ["accounts", "classic-only", "team.accounts-2", &"a".repeat(64)] {
            assert!(is_slug(id), "{id}");
        }

        // Against what is installed, at save: a tool listed as a stage, a stage as a tool, and names of nothing.
        let stages = installed();
        let unlocked = Installation { stages: &stages, tools: TOOLS, locked: false };
        let mut wrong = Arrangement::chosen(ids(&["classic", "explorer.dock", "custom.gone"]), ViewId("classic".into()));
        wrong.tools = vec!["map".into(), "explorer.pane".into()];
        let faults: Vec<String> = check_arrangement(&wrong, &unlocked).unwrap_err().iter().map(ToString::to_string).collect();
        assert_eq!(faults, [
            "views[1] · explorer.dock is a tool and cannot be a view: list it under tools",
            "views[2] · No installed view is called custom.gone",
            "tools[0] · map is a view and cannot be a tool: list it under views",
            "tools[1] · No installed tool is called explorer.pane",
        ]);
        // The tool never opens as a stage, and the references are kept for repair.
        let resolved = resolve_arrangement(&wrong, &unlocked);
        assert_eq!(open(&resolved), ["classic"]);
        assert_eq!(resolved.entries.len(), 3);
        assert!(resolved.tools.is_empty());
        assert_eq!(resolved.issues.len(), 4);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_qalo9__a_missing_first_and_a_last_usable_entry_resolve_by_the_installations_lock() {
        let view = |id: &str| Some(ViewId(id.into()));
        let faults = |resolved: &ResolvedArrangement| resolved.issues.iter().map(|issue| issue.fault.clone()).collect::<Vec<_>>();
        let unusable = |id: &str| ArrangementFault::Unusable { id: id.into() };
        // The ledger view is installed and its extension is not, so it cannot open.
        let mut stages = installed();
        stages[6].usable = false;
        let switching = Arrangement::chosen(ids(&["custom.ledger", "map", "classic"]), ViewId("custom.ledger".into()));
        let pinned = Arrangement { switch: false, configure: false, ..switching.clone() };

        for locked in [false, true] {
            let installation = Installation { stages: &stages, tools: TOOLS, locked };
            // Saving is allowed: the reference is to something installed.
            assert_eq!(check_arrangement(&switching, &installation), Ok(()));

            // Missing first, switching allowed: the next usable entry opens, locked or not.
            let resolved = resolve_arrangement(&switching, &installation);
            assert_eq!((resolved.first.clone(), open(&resolved), resolved.can_switch), (view("map"), vec!["map", "classic"], true));
            assert_eq!(resolved.entries[0], ArrangedView { id: ViewId("custom.ledger".into()), usable: false });
            assert_eq!(faults(&resolved), [
                unusable("custom.ledger"),
                ArrangementFault::FirstReplaced { first: "custom.ledger".into(), used: "map".into() },
            ]);
            assert_eq!((resolved.locked, resolved.recovery), (locked, !locked));

            // Missing first, switching off: an unlocked install opens the next entry alone; a locked one stays
            // pinned and opens nothing.
            let resolved = resolve_arrangement(&pinned, &installation);
            assert!(!resolved.can_switch && !resolved.can_configure);
            match locked {
                false => {
                    assert_eq!((resolved.first.clone(), open(&resolved)), (view("map"), vec!["map"]));
                    assert!(matches!(faults(&resolved)[1], ArrangementFault::FirstReplaced { .. }));
                }
                true => {
                    assert_eq!((resolved.first.clone(), open(&resolved)), (None, Vec::<&str>::new()));
                    assert_eq!(faults(&resolved)[1], ArrangementFault::FirstPinned { first: "custom.ledger".into() });
                }
            }
        }

        // One usable entry is left: it opens and there is nothing to switch to.
        stages[3].usable = false;
        let last = Installation { stages: &stages, tools: TOOLS, locked: true };
        let resolved = resolve_arrangement(&switching, &last);
        assert_eq!((resolved.first.clone(), open(&resolved), resolved.can_switch), (view("classic"), vec!["classic"], false));

        // The last usable entry goes too.
        let alone = Arrangement { switch: false, configure: false, ..Arrangement::chosen(ids(&["custom.ledger", "map"]), ViewId("map".into())) };
        for locked in [false, true] {
            let installation = Installation { stages: &stages, tools: TOOLS, locked };
            let resolved = resolve_arrangement(&alone, &installation);
            match locked {
                // Unlocked: Classic opens in their place and arranging is offered, whatever the document says.
                false => {
                    assert_eq!((resolved.first.clone(), open(&resolved)), (view("classic"), vec!["classic"]));
                    assert!(resolved.can_configure && resolved.recovery && !resolved.can_switch);
                    assert_eq!(faults(&resolved)[2], ArrangementFault::NothingUsable { recovered: Some("classic".into()) });
                    // The broken references keep their places ahead of the recovered view.
                    assert_eq!(resolved.entries.iter().map(|entry| (entry.id.0.as_str(), entry.usable)).collect::<Vec<_>>(), [
                        ("custom.ledger", false),
                        ("map", false),
                        ("classic", true),
                    ]);
                }
                // Locked: nothing outside the allowed set opens.
                true => {
                    assert_eq!((resolved.first.clone(), open(&resolved)), (None, Vec::<&str>::new()));
                    assert!(!resolved.can_configure && !resolved.recovery);
                    assert_eq!(faults(&resolved)[2], ArrangementFault::NothingUsable { recovered: None });
                    assert_eq!(resolved.issues[2].to_string(), "views · None of the views can open");
                }
            }
        }
        // With Classic gone too an unlocked install recovers on its first usable built-in view.
        stages[0].usable = false;
        let resolved = resolve_arrangement(&alone, &Installation { stages: &stages, tools: TOOLS, locked: false });
        assert_eq!(resolved.first, view("inspector"));
    }
}
