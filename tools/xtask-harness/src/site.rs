//! `cargo xtask site ...`: the published form of DNA OneCalc (`onecalc`, for onecalc.dnacalc.com)
//! and DNA Calc (`calc`), the project website (`content`) and the owner's tools to publish them
//! (dc-ysl; docs/plan/PUBLISHING_PLAN.md, deploy/OWNER_STEPS.md). Everything runs on the site host,
//! dna-koderbot, in a clone of the pushed master. Agents pack, serve, smoke, verify and dry-run.
//! The owner publishes and rolls back; `cargo xtask nightly` publishes `content` after a night
//! that passed (owner, 2026-12-22).
//!
//! - `site pack <site> [--allow-dirty]` builds the app's release bundle (`app::bundle`) into
//!   `target/site/<site>/<release>/`, `<release>` being `<UTC yyyymmddThhmmssZ>-<commit12>`:
//!   `index.html` pointing at `assets/<id>/boot.js`; `assets/<id>/` holding `boot.js`, the
//!   wasm-bindgen glue and the wasm, `<id>` the first 16 hex digits of a sha256 over the three; the
//!   public `build.json` (format, site, release, commit, version, built UTC, rustc, wasm-bindgen,
//!   the asset folder, and every other file's size and sha256); the workspace `LICENSE`; and
//!   `THIRD-PARTY-NOTICES.txt` (the ported-code notices of `deploy/notices/ported.txt` and the
//!   licence texts of every crate compiled into the wasm, from cargo metadata). Beside it, the
//!   uncompressed tar the host receives (`<release>.tar`: sorted entries, fixed owner, modes and
//!   the commit's time, so two packs of one commit differ only where their bytes do) and the
//!   private `<release>.pack.json` (the tar's size and sha256, build.json's sha256, the tool
//!   versions, whether the tree was dirty, and the smoke result once `site smoke` has run). It
//!   refuses a tree with changes, or a HEAD that origin/master (after a fetch) does not contain,
//!   unless `--allow-dirty`, which marks the release `-dirty`; a dirty release cannot be published.
//! - `site serve <site> [--release <dir>] [--port <n>]` serves a release (the latest packed when
//!   none is named) on 127.0.0.1 with the headers of `deploy/caddy/headers.caddy`, the snippet the
//!   host's Caddy imports, until stopped.
//! - `site smoke <site> [--release <dir>] [--browser chromium|firefox]` serves the release the
//!   same way, verifies it (below), runs the app's smoke suite against it in headless Chrome and
//!   Firefox (`app::smoke` by URL; the page's fault list includes every Content-Security-Policy
//!   violation), and records the result in the release's pack.json. `--quick` runs only the few
//!   groups of `QUICK_GROUPS`, in Chrome, and records that as `quick`: the nightly build's look at
//!   whether the pages open and calculate.
//! - `site verify <site> --url <base> [--release <dir>]` fetches the served `/build.json` and every
//!   file it lists (with curl, so a live https site is checked the same way), and checks each
//!   file's sha256, the content type of the page, scripts and wasm, and every header the snippet
//!   sets for its path; with `--release`, the served build.json must be the release's own.
//!   `--direct` asks the web server of the machine it runs on, under the site's name, so nothing
//!   between a visitor and that server (such as Cloudflare's proxy) has a part in the answer.
//! - `site publish <site> --release <dir> --dry-run [--live <url|build.json>]` shows what a
//!   publish would send (the tar, its size and sha256, the command) and how the release differs
//!   from the live build.json. Without `--dry-run` it needs `--local`: it runs on the site host
//!   itself (dna-koderbot, where the release is packed and smoked), needs a terminal on standard
//!   input and output and a clean release whose smoke passed (or `--before-smoke`, the owner's
//!   choice to switch first and smoke in parallel, recorded in published.json), and then feeds the tar to the
//!   installed receiver, `~/bin/dnacalc-site-receive publish <site>`
//!   (`deploy/host/dnacalc-site-receive`), recording the release in `deploy/site/published.json`.
//!   `--checked <nights.tsv>` (only for `content`) takes the terminal's place: the release's commit
//!   must be the newest night of that record and that night green, and its quick smoke must have
//!   passed. It then verifies the live site, asked directly (`--direct`), and switches back to
//!   the release before when they differ.
//! - `site status <site>` and `site rollback <site> --local --release <release>` ask the installed
//!   receiver on this machine; rollback passes the current release it read (`--if-current`) and
//!   needs a terminal too. Publish and rollback refuse an installed receiver that is not this
//!   checkout's `deploy/host/dnacalc-site-receive`, so the checks that run are the commit's.
//!
//! Exit code: 0 on success, 1 on a failure or refusal, 2 for a usage error.

mod blog;
mod content;
pub(crate) mod downloads;
mod llms;
pub(crate) mod marketing;

use crate::accept::utc_now;
use crate::app::{self, APPS, App, SmokeTarget};
use crate::cargo::{self, Workspace};
use calc_verdict::sha256_hex;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;

pub const USAGE: &str = "usage: cargo xtask site blog calc --out <dir> [--include-drafts]\n       cargo xtask site pack onecalc|calc|content [--allow-dirty] [--include-drafts]\n       cargo xtask site serve onecalc|calc|content [--release <dir>] [--port <n>]\n       cargo xtask site smoke onecalc|calc|content [--release <dir>] [--browser chromium|firefox | --quick]\n       cargo xtask site verify onecalc|calc|content --url <base> [--release <dir>] [--direct]\n       cargo xtask site publish onecalc|calc|content --release <dir> (--dry-run [--live <url|build.json>] | --local [--before-smoke | --checked <nights.tsv>])\n       cargo xtask site status onecalc|calc|content\n       cargo xtask site rollback onecalc|calc|content --local --release <release>\n       (publish without --dry-run, status and rollback run on the site host, dna-koderbot)";

/// Cranelift's licence, as its crates' manifests write it.
const APACHE_LLVM: &str = "Apache-2.0 WITH LLVM-exception";

/// The site snippet every host imports and the local serve reads.
pub const HEADERS_FILE: &str = "deploy/caddy/headers.caddy";
/// The notices of code ported from third parties (docs/plan/THIRD_PARTY_REVIEW.md).
pub const PORTED_NOTICES: &str = "deploy/notices/ported.txt";
/// The record of what the owner published, per site.
pub const PUBLISHED_FILE: &str = "deploy/site/published.json";

pub const BUILD_FORMAT: &str = "dnacalc-site-build/1";
pub const PACK_FORMAT: &str = "dnacalc-site-pack/1";
const CONTENT_HOST: &str = "dnacalc.com";

/// The receiver on the host, relative to the home of the user who publishes (installed there from
/// `RECEIVER_SOURCE` by the owner's setup, deploy/OWNER_STEPS.md section 1).
const RECEIVER: &str = "bin/dnacalc-site-receive";
/// The receiver's source in the repository.
const RECEIVER_SOURCE: &str = "deploy/host/dnacalc-site-receive";

/// The MIT licence's terms, after its copyright line.
const MIT_TERMS: &str =
    "Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.";

/// The wasm-bindgen release the bundle is built with (app.rs checks the CLI against it).
const WASM_BINDGEN: &str = "0.2.117";

/// One site: its name, its app and its host.
struct Site {
    key: &'static str,
    app: &'static App,
    host: &'static str,
}

fn site(key: &str) -> Option<Site> {
    match key {
        "onecalc" => Some(Site {
            key: "onecalc",
            app: &APPS[0],
            host: "onecalc.dnacalc.com",
        }),
        "calc" => Some(Site {
            key: "calc",
            app: &APPS[1],
            host: "dnacalc.com",
        }),
        "content" => Some(Site {
            key: "content",
            app: &APPS[1],
            host: CONTENT_HOST,
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// The headers.

/// The headers of `deploy/caddy/headers.caddy`, as the local serve sends them: the `header` block's
/// for every path, then each `header @matcher` line's for the paths its matcher names. The
/// `encode` block's `match` names the `Content-Type`s the host compresses; the local serve sends
/// files as they are, so it only keeps the list (a test reads it).
#[derive(Debug, Default, PartialEq)]
pub struct SiteHeaders {
    all: Vec<(String, String)>,
    rules: Vec<(Matcher, String, String)>,
    #[cfg_attr(not(test), allow(dead_code))]
    encode: Vec<String>,
}

/// `@name path ...` or `@name not path ...`.
#[derive(Clone, Debug, PartialEq)]
struct Matcher {
    outside: bool,
    paths: Vec<String>,
}

impl Matcher {
    fn matches(&self, path: &str) -> bool {
        let named = self.paths.iter().any(|pattern| match (pattern.strip_prefix('*'), pattern.strip_suffix('*')) {
            (Some(end), _) => path.ends_with(end),
            (None, Some(start)) => path.starts_with(start),
            (None, None) => path == pattern,
        });
        named != self.outside
    }
}

/// A header line's name and its quoted value.
fn header_line(line: &str) -> Result<(String, String), String> {
    let (name, value) = line
        .split_once(char::is_whitespace)
        .ok_or_else(|| format!("a header line without a value: {line:?}"))?;
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .ok_or_else(|| format!("a header value that is not quoted: {line:?}"))?;
    Ok((name.to_owned(), value.to_owned()))
}

impl SiteHeaders {
    /// Reads the snippet's text. A line it does not understand inside a `header` block, or a
    /// `header` line of another form, is refused, so the local serve never sends less than the
    /// host would.
    pub fn parse(text: &str) -> Result<SiteHeaders, String> {
        let mut headers = SiteHeaders::default();
        let mut matchers: BTreeMap<String, Matcher> = BTreeMap::new();
        let mut in_block = false;
        // The name of an open `@name {` block and its path line.
        let mut file_block: Option<(String, Option<Vec<String>>)> = None;
        // Inside `encode ... {`: 1, and 2 inside its `match {`.
        let mut encode_depth = 0;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if encode_depth > 0 {
                if line == "}" {
                    encode_depth -= 1;
                } else if encode_depth == 1 && line == "match {" {
                    encode_depth = 2;
                } else if let (2, Some(kind)) =
                    (encode_depth, line.strip_prefix("header Content-Type "))
                {
                    headers.encode.push(kind.trim().to_owned());
                } else if encode_depth == 1
                    && ["gzip", "zstd", "minimum_length"]
                        .iter()
                        .any(|word| line.split_whitespace().next() == Some(*word))
                {
                    // An encoder's level or the minimum length: nothing the local serve sends.
                } else {
                    return Err(format!(
                        "a line in the encode block the local serve does not read: {line:?}"
                    ));
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("encode ") {
                if rest.trim_end().ends_with('{') {
                    encode_depth = 1;
                }
                continue;
            }
            if in_block {
                if line == "}" {
                    in_block = false;
                } else if line.starts_with('-') {
                    // A header the host removes (`-Server`); the local serve sends none.
                } else {
                    headers.all.push(header_line(line)?);
                }
                continue;
            }
            if let Some((name, paths)) = &mut file_block {
                // `path ...` then `file`: the local serve answers a path without a file with its own 404, which
                // carries none of these headers, so the path alone decides.
                match (line, paths.is_some()) {
                    ("file", true) => {}
                    ("}", true) => {
                        let paths = paths.take().unwrap_or_default();
                        matchers.insert(name.clone(), Matcher { outside: false, paths });
                        file_block = None;
                    }
                    (_, false) if line.starts_with("path ") => {
                        *paths = Some(line.split_whitespace().skip(1).map(str::to_owned).collect());
                    }
                    _ => return Err(format!("a line in a matcher block the local serve does not read: {line:?}")),
                }
                continue;
            }
            if line == "header {" {
                in_block = true;
            } else if let Some(name) = line.strip_prefix('@').and_then(|rest| rest.strip_suffix(" {")) {
                file_block = Some((name.to_owned(), None));
            } else if let Some(rest) = line.strip_prefix('@') {
                let mut words = rest.split_whitespace();
                let name = words.next().unwrap_or_default().to_owned();
                let outside = words.clone().next() == Some("not");
                if words.nth(usize::from(outside)) != Some("path") {
                    return Err(format!("a matcher other than path: {line:?}"));
                }
                let paths: Vec<String> = words.map(str::to_owned).collect();
                if paths.iter().any(|path| path.matches('*').count() > 1) {
                    return Err(format!("a path with more than one asterisk: {line:?}"));
                }
                matchers.insert(name, Matcher { outside, paths });
            } else if let Some(rest) = line.strip_prefix("header @") {
                let (name, header) = rest
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| format!("a matched header line without a header: {line:?}"))?;
                let matcher = matchers
                    .get(name)
                    .ok_or_else(|| {
                        format!("a header line naming no matcher defined above: {line:?}")
                    })?
                    .clone();
                let (header, value) = header_line(header.trim())?;
                headers.rules.push((matcher, header, value));
            } else if line.starts_with("header") {
                return Err(format!(
                    "a header line of a form the local serve does not read: {line:?}"
                ));
            }
        }
        if in_block || file_block.is_some() {
            return Err("a header or matcher block is not closed".to_owned());
        }
        if encode_depth > 0 {
            return Err("the encode block is not closed".to_owned());
        }
        if headers.all.is_empty() {
            return Err("the snippet sets no headers".to_owned());
        }
        Ok(headers)
    }

    pub fn load(ws: &Workspace) -> Result<SiteHeaders, String> {
        let path = ws.root.join(HEADERS_FILE);
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        SiteHeaders::parse(&text).map_err(|e| format!("{HEADERS_FILE}: {e}"))
    }

    /// Whether the host compresses a response of this `Content-Type` (the `encode` block's
    /// `match`, a trailing `*` for a prefix).
    #[cfg(test)]
    pub fn compresses(&self, content_type: &str) -> bool {
        self.encode
            .iter()
            .any(|pattern| match pattern.strip_suffix('*') {
                Some(prefix) => content_type.starts_with(prefix),
                None => content_type == pattern,
            })
    }

    /// The headers a response for `path` carries.
    pub fn for_path(&self, path: &str) -> Vec<(String, String)> {
        let mut out = self.all.clone();
        for (matcher, header, value) in &self.rules {
            if matcher.matches(path) {
                out.push((header.clone(), value.clone()));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// The command line.

pub fn run(raw: &[String]) -> ExitCode {
    let ws = match std::env::current_dir()
        .map_err(|e| format!("no current directory: {e}"))
        .and_then(|cwd| Workspace::load(&cwd))
    {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("xtask site: cannot read the workspace: {e}");
            return ExitCode::from(1);
        }
    };
    let Some((command, key, rest)) = (match raw {
        [command, key, rest @ ..] => site(key).map(|site| (command.as_str(), site, rest)),
        _ => None,
    }) else {
        return usage(raw);
    };
    // The options: flags without a value, the rest with one.
    let mut flags = BTreeSet::new();
    let mut options = BTreeMap::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--allow-dirty" | "--dry-run" | "--local" | "--include-drafts" | "--before-smoke"
            | "--quick" | "--direct" => {
                flags.insert(arg.clone());
            }
            "--release" | "--port" | "--browser" | "--url" | "--live" | "--out" | "--checked" => {
                match args.next() {
                    Some(value) => {
                        options.insert(arg.clone(), value.clone());
                    }
                    None => return usage(raw),
                }
            }
            _ => return usage(raw),
        }
    }
    let option = |name: &str| options.get(name).cloned();
    let release = |ws: &Workspace| match option("--release") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => latest_release(ws, &key),
    };
    let result = match command {
        "blog" if key.key == "calc" => match option("--out") {
            Some(dir) => blog::build(
                &ws.root,
                Path::new(&dir),
                key.host,
                flags.contains("--include-drafts"),
                None,
            )
            .map(|count| println!("SITE BLOG {count} posts in {dir}")),
            None => return usage(raw),
        },
        "pack" => pack(
            &ws,
            &key,
            flags.contains("--allow-dirty"),
            flags.contains("--include-drafts"),
        )
        .map(|_| ()),
        "serve" => {
            let port = match option("--port").map(|p| p.parse::<u16>()) {
                Some(Ok(port)) => port,
                Some(Err(_)) => return usage(raw),
                None => 8080,
            };
            release(&ws).and_then(|dir| serve_forever(&ws, &dir, port))
        }
        "smoke" => {
            return match release(&ws) {
                Ok(dir) => site_smoke(
                    &ws,
                    &key,
                    &dir,
                    option("--browser").as_deref(),
                    flags.contains("--quick"),
                ),
                Err(e) => {
                    println!("SITE RESULT failed: {e}");
                    ExitCode::from(1)
                }
            };
        }
        "verify" => match option("--url") {
            Some(url) => {
                let release = option("--release").map(PathBuf::from);
                verify(&ws, &key, &url, release.as_deref(), flags.contains("--direct")).and_then(|failures| {
                    if failures.is_empty() {
                        Ok(())
                    } else {
                        Err(failures.join("\n"))
                    }
                })
            }
            None => return usage(raw),
        },
        "publish" => {
            let dir = match option("--release") {
                Some(dir) => PathBuf::from(dir),
                None => return usage(raw),
            };
            match (flags.contains("--dry-run"), flags.contains("--local")) {
                (true, false) => dry_run(&ws, &key, &dir, option("--live").as_deref()),
                (false, true) => match option("--checked") {
                    Some(nights) => publish_checked(&ws, &key, &dir, Path::new(&nights)),
                    None => attended()
                        .and_then(|()| publish(&ws, &key, &dir, flags.contains("--before-smoke"))),
                },
                _ => return usage(raw),
            }
        }
        "status" => receiver(&ws, false)
            .and_then(|program| run_receiver(&program, &["status", key.key], None))
            .map(|out| print!("{out}")),
        "rollback" => match (flags.contains("--local"), option("--release")) {
            (true, Some(release)) => rollback(&ws, &key, &release),
            _ => return usage(raw),
        },
        _ => return usage(raw),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("SITE RESULT failed: {e}");
            ExitCode::from(1)
        }
    }
}

fn usage(raw: &[String]) -> ExitCode {
    eprintln!("xtask site: unknown arguments {raw:?}\n{USAGE}");
    ExitCode::from(2)
}

/// The folder a site's releases are packed into.
fn site_dir(ws: &Workspace, site: &Site) -> PathBuf {
    ws.root.join("target").join("site").join(site.key)
}

/// The latest release packed for a site: the greatest release name (they start with the time).
fn latest_release(ws: &Workspace, site: &Site) -> Result<PathBuf, String> {
    let dir = site_dir(ws, site);
    let mut releases: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|e| format!("no release is packed in {}: {e}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("build.json").is_file())
        .collect();
    releases.sort();
    releases
        .pop()
        .ok_or_else(|| format!("no release is packed in {}", dir.display()))
}

// ---------------------------------------------------------------------------------------------
// Pack.

/// `2026-10-29T10:15:00Z` as `20261029T101500Z`.
fn compact_utc(utc: &str) -> String {
    utc.chars().filter(|c| *c != '-' && *c != ':').collect()
}

/// A record as pretty JSON with a final newline.
fn pretty(value: &Value) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// Every file under `dir`, as paths relative to it with `/`, sorted.
fn files_under(dir: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in
            fs::read_dir(&next).map_err(|e| format!("cannot list {}: {e}", next.display()))?
        {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path
                    .strip_prefix(dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(relative);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Packs `site` and returns its release folder.
fn pack(
    ws: &Workspace,
    site: &Site,
    allow_dirty: bool,
    include_drafts: bool,
) -> Result<PathBuf, String> {
    if include_drafts && site.key != "content" {
        return Err("--include-drafts is for the content site's local preview".to_owned());
    }
    let status = cargo::git(&ws.root, &["status", "--porcelain"])?;
    let dirty = !status.trim().is_empty();
    if !allow_dirty {
        if dirty {
            return Err("the tree has changes; commit them, or pack with --allow-dirty for a release that cannot be published".to_owned());
        }
        cargo::git(&ws.root, &["fetch", "-q", "origin"])?;
        cargo::git(
            &ws.root,
            &["merge-base", "--is-ancestor", "HEAD", "origin/master"],
        )
        .map_err(|_| "HEAD is not on origin/master; push it first".to_owned())?;
    }
    let commit = cargo::git(&ws.root, &["rev-parse", "HEAD"])?
        .trim()
        .to_owned();
    let commit_time: u64 = cargo::git(&ws.root, &["show", "-s", "--format=%ct", "HEAD"])?
        .trim()
        .parse()
        .map_err(|e| format!("the commit's time: {e}"))?;
    let built = utc_now();
    let release = format!(
        "{}-{}{}",
        compact_utc(&built),
        &commit[..12],
        match (dirty, include_drafts) {
            (true, _) => "-dirty",
            (false, true) => "-preview",
            (false, false) => "",
        }
    );
    // Before the long builds: a crate without a notice stops the pack here.
    let mut notices = notices(ws, &site_apps(site))?;
    let base = site_dir(ws, site);
    let staging = base.join(".staging");
    let _ = fs::remove_dir_all(&staging);
    let staged_assets = staging.join("assets");
    let mut classic_preview = None;
    let entries = if site.key == "content" {
        let explorer = stage_app(ws, &APPS[0], &staged_assets.join("explorer"))?;
        let calc = stage_app(ws, site.app, &staged_assets.join("calc"))?;
        // /app/preview/ is the same app at a second address, so it uses the same files. A second copy made
        // the release larger than the host's receiver takes (2026-12-24).
        classic_preview = Some(calc.clone());
        marketing::stage_assets(ws, &staged_assets)?;
        (calc, Some(explorer))
    } else {
        (stage_app(ws, site.app, &staged_assets)?, None)
    };
    let dir = base.join(&release);
    let _ = fs::remove_dir_all(&dir);
    leave_out_names(&staged_assets)?;
    add_small_copies(&staged_assets)?;
    let id = copy_assets(&staged_assets, &dir)?;
    let prefix = format!("/assets/{id}");
    let version = workspace_version(ws)?;
    if let (calc, Some(explorer)) = entries {
        marketing::build(
            ws,
            &dir,
            &prefix,
            &calc,
            &explorer,
            &commit,
            &version,
            &built,
            include_drafts,
        )?;
        notices.push_str("\nPlayground visualizations: D3 7.8.5\n\n");
        notices.push_str(
            &fs::read_to_string(ws.root.join("docs/fun/vendor/d3.LICENSE.txt"))
                .map_err(|e| e.to_string())?,
        );
    } else {
        write(
            &dir.join("index.html"),
            app_page(entries.0, &prefix)?.as_bytes(),
        )?;
        if site.key == "calc" {
            blog::build(&ws.root, &dir, site.host, false, None)?;
        }
    }
    if let Some(page) = classic_preview {
        let page = app_page(page, &format!("{prefix}/calc"))?;
        let page = marketing::with_site_metadata(page, &prefix);
        write_nested(&dir.join("app/preview/index.html"), page.as_bytes())?;
    }
    write(&dir.join("LICENSE"), &read(&ws.root.join("LICENSE"))?)?;
    write(&dir.join("THIRD-PARTY-NOTICES.txt"), notices.as_bytes())?;
    let _ = fs::remove_dir_all(&staging);

    // build.json: every other file's size and hash.
    let mut files = Map::new();
    for name in files_under(&dir)? {
        let bytes = read(&dir.join(&name))?;
        files.insert(
            name,
            json!({ "bytes": bytes.len(), "sha256": sha256_hex(&bytes) }),
        );
    }
    let (_, rustc) = cargo::rustc_version()?;
    let rustc = rustc
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    let build = json!({
        "format": BUILD_FORMAT,
        "site": site.key,
        "release": release,
        "commit": commit,
        "version": version,
        "built_utc": built,
        "rustc": rustc,
        "wasm_bindgen": WASM_BINDGEN,
        "assets": id,
        "files": files,
    });
    let build_bytes = pretty(&build)?;
    write(&dir.join("build.json"), &build_bytes)?;

    // The tar the host receives.
    let mut entries: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    let mut folders = BTreeSet::new();
    for name in files_under(&dir)? {
        let mut parent = String::new();
        for segment in name
            .split('/')
            .rev()
            .skip(1)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            parent.push_str(segment);
            parent.push('/');
            folders.insert(parent.clone());
        }
        entries.push((format!("{release}/{name}"), Some(read(&dir.join(&name))?)));
    }
    entries.push((format!("{release}/"), None));
    for folder in folders {
        entries.push((format!("{release}/{folder}"), None));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let tar = tar(&entries, commit_time)?;
    let tar_path = base.join(format!("{release}.tar"));
    write(&tar_path, &tar)?;
    let pack = json!({
        "format": PACK_FORMAT,
        "site": site.key,
        "host": site.host,
        "release": release,
        "commit": commit,
        "dirty": dirty,
        "include_drafts": include_drafts,
        "built_utc": built,
        "tar": { "file": format!("{release}.tar"), "bytes": tar.len(), "sha256": sha256_hex(&tar) },
        "build_json_sha256": sha256_hex(&build_bytes),
        "tools": { "rustc": rustc, "wasm_bindgen": WASM_BINDGEN },
        "smoke": Value::Null,
    });
    write(&base.join(format!("{release}.pack.json")), &pretty(&pack)?)?;
    for (name, value) in build["files"].as_object().into_iter().flatten() {
        println!("SITE file {name}: {} bytes", value["bytes"]);
    }
    println!(
        "SITE packed {} release {release}: {} ({} bytes, sha256 {}){}",
        site.key,
        tar_path.display(),
        tar.len(),
        sha256_hex(&tar),
        if dirty {
            "; DIRTY, cannot be published"
        } else {
            ""
        }
    );
    Ok(dir)
}

/// Bundle through the regular app command and keep its page outside the asset hash.
fn stage_app(ws: &Workspace, app: &App, out: &Path) -> Result<String, String> {
    app::bundle(ws, app, out)?;
    let entry = out.join("index.html");
    let page = fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    fs::remove_file(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    Ok(page)
}

/// Leaves the list of function names out of every program: only a debugger reads it, and it was 13 MB of the 248 MB of a
/// release (28 December 2026). `app bundle` keeps it, so a fault can be traced there.
fn leave_out_names(staged: &Path) -> Result<(), String> {
    for name in files_under(staged)? {
        if name.ends_with(".wasm") {
            let path = staged.join(&name);
            let program = read(&path)?;
            let short = without_names(&program).ok_or_else(|| format!("{name}: not a WebAssembly program"))?;
            println!("SITE {name}: {} bytes of names left out", program.len() - short.len());
            write(&path, &short)?;
        }
    }
    Ok(())
}

/// A WebAssembly module without its custom section `name`.
fn without_names(module: &[u8]) -> Option<Vec<u8>> {
    fn length(bytes: &mut &[u8]) -> Option<usize> {
        let mut value = 0;
        for shift in (0..35).step_by(7) {
            let (&byte, rest) = bytes.split_first()?;
            *bytes = rest;
            value |= usize::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    let (header, mut rest) = module.split_at_checked(8)?;
    if !header.starts_with(b"\0asm") {
        return None;
    }
    let mut out = header.to_vec();
    while let Some((&kind, mut after)) = rest.split_first() {
        let size = length(&mut after)?;
        let (content, next) = after.split_at_checked(size)?;
        let mut name = content;
        let is_names = kind == 0 && length(&mut name).and_then(|n| name.get(..n)) == Some(&b"name"[..]);
        if !is_names {
            out.extend_from_slice(&rest[..rest.len() - next.len()]);
        }
        rest = next;
    }
    Some(out)
}

/// The smallest asset that gets a ready-compressed copy; the server compresses the others as it sends them.
const SMALL_COPY_FROM: usize = 64 * 1024;

/// Puts a Brotli copy beside every large program, script and stylesheet: at its strongest, which takes minutes
/// and so can't be done while a browser waits. Two thirds of what gzip makes of the programs.
fn add_small_copies(staged: &Path) -> Result<(), String> {
    let mut large = Vec::new();
    for name in files_under(staged)? {
        if [".wasm", ".js", ".css", ".code"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            let bytes = read(&staged.join(&name))?;
            if bytes.len() >= SMALL_COPY_FROM {
                large.push((name, bytes));
            }
        }
    }
    std::thread::scope(|scope| {
        let running: Vec<_> = large
            .iter()
            .map(|(name, bytes)| {
                scope.spawn(move || {
                    let small = small_copy::brotli_copy(bytes).map_err(|e| format!("{name}: {e}"))?;
                    println!("SITE {name}: {} bytes, {} as sent", bytes.len(), small.len());
                    write(&staged.join(format!("{name}{}", app::BROTLI)), &small)
                })
            })
            .collect();
        running
            .into_iter()
            .try_for_each(|one| one.join().map_err(|_| "compressing an asset panicked".to_owned())?)
    })
}

fn copy_assets(staged: &Path, release: &Path) -> Result<String, String> {
    let assets = files_under(staged)?;
    let mut listing = String::new();
    for name in &assets {
        let bytes = read(&staged.join(name))?;
        listing.push_str(&format!("{name}\0{}\n", sha256_hex(&bytes)));
    }
    let id = sha256_hex(listing.as_bytes())[..16].to_owned();
    let dir = release.join("assets").join(&id);
    for name in &assets {
        write_nested(&dir.join(name), &read(&staged.join(name))?)?;
    }
    Ok(id)
}

fn write_nested(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let folder = path
        .parent()
        .ok_or("output file needs a parent directory")?;
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    write(path, bytes)
}

fn app_page(mut page: String, prefix: &str) -> Result<String, String> {
    for (attribute, name) in [("src", "boot.js"), ("href", "app.css")] {
        let from = format!("{attribute}=\"{name}\"");
        if page.matches(&from).count() != 1 {
            return Err(format!("the page does not load {name} once ({from})"));
        }
        page = page.replace(&from, &format!("{attribute}=\"{prefix}/{name}\""));
    }
    // The icons and manifest the page links sit beside its scripts (dc-9oe02).
    for name in app::PAGE_ICON_LINKS {
        page = page.replace(
            &format!("href=\"{name}\""),
            &format!("href=\"{prefix}/{name}\""),
        );
    }
    // So do the scripts it asks for early.
    let early: Vec<String> = page
        .lines()
        .filter(|line| line.contains("rel=\"modulepreload\""))
        .map(str::to_owned)
        .collect();
    for line in early {
        page = page.replace(&line, &line.replace("href=\"", &format!("href=\"{prefix}/")));
    }
    Ok(page)
}

/// The workspace's version (`[workspace.package] version`).
fn workspace_version(ws: &Workspace) -> Result<String, String> {
    let manifest = fs::read_to_string(ws.root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    version_from_manifest(&manifest)
}

fn version_from_manifest(manifest: &str) -> Result<String, String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
        } else if in_package
            && let Some(value) = line.strip_prefix("version")
            && let Some(value) = value.trim().strip_prefix('=')
        {
            return Ok(value.trim().trim_matches('"').to_owned());
        }
    }
    Err("Cargo.toml has no [workspace.package] version".to_owned())
}

/// An uncompressed ustar archive of `entries` (a folder's name ends with `/` and has no bytes),
/// every entry owned by 0:0 with mode 0644 (0755 for a folder) and the time `mtime`.
pub fn tar(entries: &[(String, Option<Vec<u8>>)], mtime: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for (name, bytes) in entries {
        let mut header = [0u8; 512];
        let (prefix, short) = if name.len() <= 100 {
            ("", name.as_str())
        } else {
            let split = name[..name.len().min(156)]
                .rfind('/')
                .filter(|at| name.len() - at - 1 <= 100 && *at <= 155)
                .ok_or_else(|| format!("a path too long for a tar header: {name}"))?;
            (&name[..split], &name[split + 1..])
        };
        let field = |header: &mut [u8; 512], at: usize, text: &str| {
            header[at..at + text.len()].copy_from_slice(text.as_bytes());
        };
        field(&mut header, 0, short);
        let size = bytes.as_ref().map_or(0, Vec::len);
        field(
            &mut header,
            100,
            if bytes.is_some() {
                "0000644"
            } else {
                "0000755"
            },
        );
        field(&mut header, 108, "0000000");
        field(&mut header, 116, "0000000");
        field(&mut header, 124, &format!("{size:011o}"));
        field(&mut header, 136, &format!("{mtime:011o}"));
        field(&mut header, 148, "        ");
        header[156] = if bytes.is_some() { b'0' } else { b'5' };
        field(&mut header, 257, "ustar");
        field(&mut header, 263, "00");
        field(&mut header, 345, prefix);
        let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
        field(&mut header, 148, &format!("{sum:06o}"));
        header[154] = 0;
        header[155] = b' ';
        out.extend_from_slice(&header);
        if let Some(bytes) = bytes {
            out.extend_from_slice(bytes);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

/// Match Cargo's target-specific package list to metadata. Reject ambiguous name/version
/// pairs rather than silently attributing a notice to the wrong source.
fn notice_packages(
    packages: &BTreeMap<String, &Value>,
    listing: &str,
) -> Result<BTreeSet<String>, String> {
    let mut seen = BTreeSet::new();
    for line in listing.lines().filter(|line| !line.trim().is_empty()) {
        let mut words = line.split_whitespace();
        let name = words.next().ok_or("cargo tree omitted a package name")?;
        let version = words
            .next()
            .and_then(|s| s.strip_prefix('v'))
            .ok_or_else(|| format!("cargo tree omitted the version: {line}"))?;
        let matches = packages
            .iter()
            .filter(|(_, p)| p["name"] == name && p["version"] == version)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(format!(
                "cargo tree package {line:?} has {} metadata identities; its notice cannot be attributed",
                matches.len()
            ));
        }
        seen.insert(matches[0].0.clone());
    }
    if seen.is_empty() {
        return Err("cargo tree listed no application packages".into());
    }
    Ok(seen)
}

/// The apps whose WebAssembly a site carries.
fn site_apps(site: &Site) -> Vec<&'static App> {
    if site.key == "content" {
        vec![site.app, &APPS[0]]
    } else {
        vec![site.app]
    }
}

/// THIRD-PARTY-NOTICES.txt: the ported-code notices, then the licence texts of every
/// crate compiled into the apps' wasm (cargo metadata for wasm32: the app's normal dependencies, not
/// build scripts or procedural macros, which run at build time), each text once with the crates
/// that carry it.
fn notices(ws: &Workspace, apps: &[&App]) -> Result<String, String> {
    let mut command = Command::new(cargo::cargo_program());
    command
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            cargo::WASM_TARGET,
        ])
        .current_dir(&ws.root);
    let out = cargo::output(&mut command)?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            cargo::tail(&out.stderr, 20)
        ));
    }
    let metadata: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("cargo metadata printed no JSON: {e}"))?;
    let packages: BTreeMap<String, &Value> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?.to_owned(), p)))
        .collect();
    // Metadata unifies features across workspace members, including native JIT consumers.
    // Cargo tree resolves these roots for the actual target, omitting host-only build scripts
    // and procedural macros. Metadata still supplies the exact manifests and licence files.
    let mut command = Command::new(cargo::cargo_program());
    command
        .args([
            "tree",
            "--locked",
            "--target",
            cargo::WASM_TARGET,
            "--edges",
            "normal,no-proc-macro",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--color",
            "never",
        ])
        .current_dir(&ws.root);
    for app in apps {
        for root in std::iter::once(app.package).chain(app.workers.iter().map(|&(package, _)| package)) {
            command.args(["--package", root]);
        }
    }
    let out = cargo::output(&mut command)?;
    if !out.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            cargo::tail(&out.stderr, 20)
        ));
    }
    let listing = std::str::from_utf8(&out.stdout)
        .map_err(|e| format!("cargo tree printed invalid UTF-8: {e}"))?;
    let seen = notice_packages(&packages, listing)?;
    // Each licence text, by hash, with the crates that carry it.
    let mut texts: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    let mut crates = Vec::new();
    // The Apache text with LLVM's exception names no copyright holder, so it is the same for every
    // crate under it. Cranelift ships it in some of its crates only.
    let mut apache_llvm: Option<String> = None;
    let mut without_apache_llvm: Vec<(String, PathBuf)> = Vec::new();
    for id in &seen {
        let Some(package) = packages.get(id) else {
            continue;
        };
        if package["source"].is_null() {
            continue; // the workspace's own crates: LICENSE
        }
        let name = format!(
            "{} {} ({})",
            package["name"].as_str().unwrap_or_default(),
            package["version"].as_str().unwrap_or_default(),
            package["license"]
                .as_str()
                .unwrap_or("no licence expression")
        );
        let folder = Path::new(package["manifest_path"].as_str().unwrap_or_default())
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let mut found = 0;
        let mut entries: Vec<PathBuf> = fs::read_dir(&folder)
            .map_err(|e| format!("cannot list {}: {e}", folder.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        entries.sort();
        for path in entries {
            let file = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_uppercase();
            if ["LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"]
                .iter()
                .any(|prefix| file.starts_with(prefix))
            {
                let text = String::from_utf8_lossy(&read(&path)?).trim().to_owned();
                let hash = sha256_hex(text.as_bytes());
                if package["license"] == APACHE_LLVM && file.starts_with("LICEN") {
                    apache_llvm.get_or_insert_with(|| hash.clone());
                }
                texts
                    .entry(hash)
                    .or_insert_with(|| (text, BTreeSet::new()))
                    .1
                    .insert(name.clone());
                found += 1;
            }
        }
        if found == 0 && package["license"] == APACHE_LLVM {
            without_apache_llvm.push((name.clone(), folder));
        } else if found == 0 {
            // A crate that ships no licence file: under MIT (alone or as a choice), the MIT text
            // with the authors its manifest names as the copyright holders.
            let expression = package["license"].as_str().unwrap_or_default();
            if !expression
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .any(|id| id == "MIT")
            {
                return Err(format!(
                    "{name} carries no licence file in {} and is not under MIT; its notice must be added by hand",
                    folder.display()
                ));
            }
            let authors: Vec<String> = package["authors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|author| {
                    author
                        .split('<')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                })
                .collect();
            let holders = if authors.is_empty() {
                format!(
                    "the authors of {}",
                    package["name"].as_str().unwrap_or_default()
                )
            } else {
                authors.join(", ")
            };
            let text = format!(
                "MIT License (the crate ships no licence file; its manifest names MIT and these\nauthors)\n\nCopyright (c) {holders}\n\n{MIT_TERMS}"
            );
            texts
                .entry(sha256_hex(text.as_bytes()))
                .or_insert_with(|| (text, BTreeSet::new()))
                .1
                .insert(name.clone());
        }
        crates.push(name);
    }
    for (name, folder) in without_apache_llvm {
        apache_llvm
            .as_ref()
            .and_then(|hash| texts.get_mut(hash))
            .ok_or_else(|| {
                format!(
                    "{name} carries no licence file in {} and no other crate in the site carries that licence; its notice must be added by hand",
                    folder.display()
                )
            })?
            .1
            .insert(name);
    }
    let ported = String::from_utf8(read(&ws.root.join(PORTED_NOTICES))?)
        .map_err(|_| format!("{PORTED_NOTICES} is not UTF-8"))?;
    let rule = "=".repeat(78);
    let mut out = format!(
        "Third-party notices for {} (dnacalc.com).\n\nDNA Calc's own code is under the MIT licence in LICENSE. The release also carries\ncode ported from third parties into DNA Calc's crates, and the crates below, compiled\ninto its WebAssembly modules. Their notices follow.\n\n{rule}\nPart 1. Code ported into DNA Calc's crates\n{rule}\n\n{}\n\n{rule}\nPart 2. Crates compiled into the modules ({} crates)\n{rule}\n\n",
        apps.iter()
            .map(|app| app.package)
            .collect::<Vec<_>>()
            .join(", "),
        ported.trim_end(),
        crates.len()
    );
    for name in &crates {
        out.push_str(&format!("- {name}\n"));
    }
    for (text, names) in texts.values() {
        out.push_str(&format!(
            "\n{rule}\nUsed by: {}\n{rule}\n\n{text}\n",
            names.iter().cloned().collect::<Vec<_>>().join("; ")
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Serve and smoke.

fn serve_forever(ws: &Workspace, dir: &Path, port: u16) -> Result<(), String> {
    let headers = Arc::new(SiteHeaders::load(ws)?);
    let port = app::serve_on(dir.to_path_buf(), Some(headers), port)?;
    println!(
        "SITE serving {} at http://127.0.0.1:{port}/ with the headers of {HEADERS_FILE}; stop with Ctrl+C",
        dir.display()
    );
    loop {
        std::thread::park();
    }
}

/// What `site smoke --quick` runs: typing and calculating in each app, and a new sheet.
const QUICK_GROUPS: &[&str] = &["formulas", "classic-typing", "classic-new-sheet-button"];

fn site_smoke(
    ws: &Workspace,
    site: &Site,
    dir: &Path,
    browser: Option<&str>,
    quick: bool,
) -> ExitCode {
    let headers = match SiteHeaders::load(ws) {
        Ok(headers) => Arc::new(headers),
        Err(e) => {
            println!("SITE RESULT failed: {e}");
            return ExitCode::from(1);
        }
    };
    let port = match app::serve(dir.to_path_buf(), Some(headers)) {
        Ok(port) => port,
        Err(e) => {
            println!("SITE RESULT failed: {e}");
            return ExitCode::from(1);
        }
    };
    let base = format!("http://127.0.0.1:{port}/");
    println!("SITE serving {} at {base}", dir.display());
    let verified = match verify(ws, site, &base, Some(dir), false) {
        Ok(failures) => failures,
        Err(e) => vec![e],
    };
    for failure in &verified {
        println!("SITE verify failed: {failure}");
    }
    let fronts: &[(&App, &str)] = if site.key == "content" {
        &[(&APPS[0], "onecalc/"), (&APPS[1], "app/"), (&APPS[1], "app/preview/")]
    } else {
        &[(site.app, "")]
    };
    let mut smoked = true;
    for (app, route) in fronts {
        let target = SmokeTarget::Url(format!("{base}{route}"));
        smoked &= if quick {
            app::smoke_groups(ws, app, target, "chromium", QUICK_GROUPS)
        } else {
            app::smoke(ws, app, target, browser, None)
        } == ExitCode::SUCCESS;
    }
    let passed = verified.is_empty() && smoked;
    // The result goes into the release's pack.json.
    let pack_path = dir.with_extension("pack.json");
    if let Ok(bytes) = fs::read(&pack_path)
        && let Ok(mut pack) = serde_json::from_slice::<Value>(&bytes)
    {
        pack[if quick { "quick" } else { "smoke" }] = json!({
            "passed": passed,
            "verified": verified.is_empty(),
            "browsers": if quick { Some("chromium") } else { browser }.map_or_else(|| json!(["chromium", "firefox"]), |b| json!([b])),
            "utc": utc_now(),
        });
        if let Ok(text) = pretty(&pack) {
            let _ = fs::write(&pack_path, text);
        }
    }
    println!(
        "SITE RESULT {}: {} release {} served with the site headers; verify {}, smoke {}",
        if passed { "passed" } else { "failed" },
        site.key,
        dir.file_name().unwrap_or_default().to_string_lossy(),
        if verified.is_empty() {
            "passed"
        } else {
            "failed"
        },
        if smoked { "passed" } else { "failed" }
    );
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

// ---------------------------------------------------------------------------------------------
// Verify.

/// One response: its status, its headers (names lower-cased) and its body.
struct Fetched {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Fetched {
    fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// curl's `--resolve` value that sends a request for `url` to this machine. The name, and so the
/// certificate and the site Caddy picks, stay the ones in `url`.
fn to_this_machine(url: &str) -> Result<String, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("{url} is not a web address"))?;
    let host = rest.split('/').next().unwrap_or_default();
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port),
        None => (host, if scheme == "https" { "443" } else { "80" }),
    };
    Ok(format!("{name}:{port}:127.0.0.1"))
}

/// GETs `url` with curl (no compression asked for, so the bytes are the file's). `direct` asks
/// the web server of this machine.
fn fetch(url: &str, direct: bool) -> Result<Fetched, String> {
    fetch_with(url, direct, &[])
}

/// [`fetch`] with more arguments for curl.
fn fetch_with(url: &str, direct: bool, more: &[&str]) -> Result<Fetched, String> {
    let mut curl = Command::new("curl");
    curl.args(["-sS", "-i", "--http1.1", "--max-time", "60"]).args(more);
    if direct {
        curl.args(["--noproxy", "*", "--resolve", &to_this_machine(url)?]);
    }
    let out = cargo::output(curl.arg(url).stdin(Stdio::null()))?;
    if !out.status.success() {
        return Err(format!("curl {url}: {}", cargo::text(&out.stderr).trim()));
    }
    let split = out
        .stdout
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("{url}: an answer without a header"))?;
    let head = String::from_utf8_lossy(&out.stdout[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{url}: no status line"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    Ok(Fetched {
        status,
        headers,
        body: out.stdout[split + 4..].to_vec(),
    })
}

/// Checks the site served at `base` against its own `/build.json` (and, with `release`, that this
/// is the release's): every file's bytes, the content types and the snippet's headers. The
/// failures, empty when it passed.
fn verify(
    ws: &Workspace,
    site: &Site,
    base: &str,
    release: Option<&Path>,
    direct: bool,
) -> Result<Vec<String>, String> {
    let headers = SiteHeaders::load(ws)?;
    let base = base.trim_end_matches('/');
    let mut failures = Vec::new();
    let build = fetch(&format!("{base}/build.json"), direct)?;
    if build.status != 200 {
        return Err(format!("{base}/build.json answered {}", build.status));
    }
    if let Some(release) = release {
        let local = read(&release.join("build.json"))?;
        if local != build.body {
            failures.push("the served build.json is not the release's".to_owned());
        }
    }
    let record: Value = serde_json::from_slice(&build.body)
        .map_err(|e| format!("the served build.json is not JSON: {e}"))?;
    if record["format"] != BUILD_FORMAT {
        failures.push(format!("build.json's format is {}", record["format"]));
    }
    if record["site"].as_str() != Some(site.key) {
        failures.push(format!(
            "build.json names site {}, expected {}",
            record["site"], site.key
        ));
    }
    let mut checked = 0;
    let mut uncompressed = 0;
    let files = record["files"]
        .as_object()
        .ok_or("build.json has no files map")?;
    if !files.contains_key("index.html") {
        failures.push("build.json omits index.html".to_owned());
    }
    let content_site = site.key == "content";
    if content_site && !files.contains_key(llms::FILE) {
        failures.push(format!("build.json omits {}", llms::FILE));
    }
    let mut discovery = llms::Served::default();
    let mut paths = Vec::new();
    for name in files.keys() {
        paths.push((format!("/{name}"), name.clone()));
        if let Some(directory) = name.strip_suffix("index.html")
            && (directory.is_empty() || directory.ends_with('/'))
        {
            paths.push((format!("/{directory}"), name.clone()));
        }
    }
    paths.push(("/build.json".to_owned(), "build.json".to_owned()));
    for (path, name) in paths {
        let got = match fetch(&format!("{base}{path}"), direct) {
            Ok(got) => got,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        if got.status != 200 {
            failures.push(format!("{path} answered {}", got.status));
            continue;
        }
        if let Some(expected) = files.get(&name).and_then(|f| f["sha256"].as_str())
            && sha256_hex(&got.body) != expected
        {
            failures.push(format!("{path}: the served bytes are not build.json's"));
        }
        let want = app::content_type(&name);
        let served = got.header("content-type").unwrap_or_default();
        let essence = |t: &str| {
            t.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        };
        // Caddy names no type for a .br asked for by its own name, which no page does, nor for forms.code, which the page
        // reads as bytes: without a type a file is plain data (RFC 9110, 8.3). The worker reads its fonts as bytes too.
        let untyped = |served: &str| served.is_empty() && matches!(want, "application/octet-stream" | "font/ttf");
        if essence(served) != essence(want) && !name.ends_with(app::BROTLI) && !untyped(served) {
            failures.push(format!("{path}: content type {served:?}, not {want:?}"));
        }
        for (header, value) in headers.for_path(&path) {
            match got.header(&header) {
                Some(served) if served == value => {}
                Some(served) => {
                    failures.push(format!("{path}: {header} is {served:?}, not {value:?}"))
                }
                None => failures.push(format!("{path}: no {header} header")),
            }
        }
        // Asked as a browser asks: the ready-compressed copy, still under the file's own type.
        let small = format!("{name}{}", app::BROTLI);
        if let Some(expected) = files.get(&small).and_then(|f| f["sha256"].as_str()) {
            match fetch_with(&format!("{base}{path}"), direct, &["-H", "Accept-Encoding: br"]) {
                Err(e) => failures.push(e),
                Ok(got) if got.header("content-encoding") != Some("br") => uncompressed += 1,
                Ok(got) => {
                    if sha256_hex(&got.body) != expected {
                        failures.push(format!("{path}: the compressed bytes are not build.json's"));
                    }
                    let served = got.header("content-type").unwrap_or_default();
                    if essence(served) != essence(want) && !untyped(served) {
                        failures.push(format!("{path}: compressed, its content type is {served:?}, not {want:?}"));
                    }
                }
            }
        }
        if content_site {
            discovery.remember(&path, &name, got.body, &mut failures);
        }
        checked += 1;
    }
    if content_site {
        discovery.check(&mut failures);
    }
    // Not a failure: a proxy in front may choose another compression, and the site works either way.
    if uncompressed > 0 {
        println!("SITE verify: {uncompressed} files have a Brotli copy that {base} does not send; is deploy/caddy/sites.caddy installed?");
    }
    if failures.is_empty() {
        println!(
            "SITE verify passed: {base}{}: release {}, {checked} paths, bytes, types and headers as {HEADERS_FILE} sets them",
            if direct { " (this machine's web server)" } else { "" },
            record["release"].as_str().unwrap_or("?")
        );
    }
    Ok(failures)
}

// ---------------------------------------------------------------------------------------------
// Publish, status, rollback.

fn pack_record(dir: &Path) -> Result<Value, String> {
    let path = dir.with_extension("pack.json");
    serde_json::from_slice(&read(&path)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a publish of `dir` would send, and how it differs from the live build.json.
fn dry_run(ws: &Workspace, site: &Site, dir: &Path, live: Option<&str>) -> Result<(), String> {
    let pack = pack_record(dir)?;
    let build: Value = serde_json::from_slice(&read(&dir.join("build.json"))?)
        .map_err(|e| format!("build.json: {e}"))?;
    let release = build["release"].as_str().unwrap_or_default();
    println!("SITE publish {} (dry run): release {release}", site.key);
    println!(
        "SITE would send {} ({} bytes, sha256 {}) on the host with: ~/bin/dnacalc-site-receive publish {} < {}",
        pack["tar"]["file"].as_str().unwrap_or_default(),
        pack["tar"]["bytes"],
        pack["tar"]["sha256"].as_str().unwrap_or_default(),
        site.key,
        pack["tar"]["file"].as_str().unwrap_or_default()
    );
    for refusal in refusals(&pack, false) {
        println!("SITE a publish would refuse: {refusal}");
    }
    let Some(live) = live else {
        println!("SITE no live build.json given (--live): every file is new to the host");
        return Ok(());
    };
    let live: Value = if live.starts_with("http://") || live.starts_with("https://") {
        let got = fetch(&format!("{}/build.json", live.trim_end_matches('/')), false)?;
        if got.status != 200 {
            println!(
                "SITE the live site serves no build.json (status {}): it is not a packed release, and every file is new",
                got.status
            );
            return Ok(());
        }
        serde_json::from_slice(&got.body).map_err(|e| format!("the live build.json: {e}"))?
    } else {
        serde_json::from_slice(&read(Path::new(live))?)
            .map_err(|e| format!("the live build.json: {e}"))?
    };
    println!(
        "SITE live release {} (commit {}), to be replaced by {release} (commit {})",
        live["release"].as_str().unwrap_or("?"),
        live["commit"].as_str().unwrap_or("?"),
        build["commit"].as_str().unwrap_or("?")
    );
    let empty = Map::new();
    let old = live["files"].as_object().unwrap_or(&empty);
    let new = build["files"].as_object().unwrap_or(&empty);
    for (name, value) in new {
        match old.get(name) {
            None => println!("SITE   new      {name} ({} bytes)", value["bytes"]),
            Some(was) if was["sha256"] != value["sha256"] => {
                println!(
                    "SITE   changed  {name} ({} to {} bytes)",
                    was["bytes"], value["bytes"]
                )
            }
            Some(_) => println!("SITE   same     {name}"),
        }
    }
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        println!("SITE   gone     {name} (its asset folder stays on the host)");
    }
    let _ = ws;
    Ok(())
}

/// Why a release cannot be published. `before_smoke` is the owner's choice to switch the site
/// while the release's smoke still runs (2026-12-14): only the smoke condition is waived.
fn refusals(pack: &Value, before_smoke: bool) -> Vec<String> {
    let mut out = Vec::new();
    if pack["dirty"] != json!(false) {
        out.push("the release was packed from a tree with changes".to_owned());
    }
    if pack["include_drafts"] == json!(true) {
        out.push("it includes local blog drafts".to_owned());
    }
    if pack["smoke"]["passed"] != json!(true) && !before_smoke {
        out.push("its smoke has not passed (cargo xtask site smoke)".to_owned());
    }
    out
}

/// The receiver installed on this machine, `~/bin/dnacalc-site-receive`. With `exact`, it must be
/// byte for byte this checkout's `deploy/host/dnacalc-site-receive`; otherwise a difference is
/// only reported.
fn receiver(ws: &Workspace, exact: bool) -> Result<PathBuf, String> {
    if cfg!(windows) {
        return Err("publish, status and rollback run on the site host (ssh -t dna-koderbot), not on Windows".to_owned());
    }
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    installed_receiver(Path::new(&home), &ws.root, exact)
}

fn installed_receiver(home: &Path, root: &Path, exact: bool) -> Result<PathBuf, String> {
    let installed = home.join(RECEIVER);
    let bytes = fs::read(&installed).map_err(|e| {
        format!(
            "no receiver at {} ({e}); install it: install -m 755 {RECEIVER_SOURCE} ~/{RECEIVER}",
            installed.display()
        )
    })?;
    if bytes != read(&root.join(RECEIVER_SOURCE))? {
        let message = format!(
            "{} is not this checkout's {RECEIVER_SOURCE}; install it: install -m 755 {RECEIVER_SOURCE} ~/{RECEIVER}",
            installed.display()
        );
        if exact {
            return Err(message);
        }
        eprintln!("SITE note: {message}");
    }
    Ok(installed)
}

/// Runs a receiver command; standard input from `input` when given.
fn run_receiver(program: &Path, args: &[&str], input: Option<&Path>) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args);
    match input {
        Some(path) => {
            command.stdin(Stdio::from(
                fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?,
            ));
        }
        None => {
            command.stdin(Stdio::null());
        }
    }
    let out = cargo::output(&mut command)?;
    if !out.status.success() {
        return Err(format!(
            "{} {}: {}",
            program.display(),
            args.join(" "),
            cargo::text(&out.stderr).trim()
        ));
    }
    Ok(cargo::text(&out.stdout))
}

/// A publish and a rollback run only with a person at a terminal: never from an agent's or a
/// script's pipe.
fn attended() -> Result<(), String> {
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        Ok(())
    } else {
        Err(
            "this command runs only at a terminal (the owner's publish); none is attached"
                .to_owned(),
        )
    }
}

/// Why the nightly build may not publish this release: only the newest night's own commit, and
/// only after that night and the quick smoke passed.
fn checked_refusals(pack: &Value, night: Option<&xtask::nightly::Night>) -> Vec<String> {
    let mut out = Vec::new();
    match night {
        Some(night) if night.result == "green" && night.commit.len() >= 9 => {
            if !pack["commit"].as_str().unwrap_or_default().starts_with(&night.commit) {
                out.push(format!("the newest night checked {}, not this release's commit", night.commit));
            }
        }
        _ => out.push("the newest nightly build did not pass".to_owned()),
    }
    if pack["quick"]["passed"] != json!(true) {
        out.push("its quick smoke has not passed (cargo xtask site smoke --quick)".to_owned());
    }
    out
}

/// The nightly build's publish (owner, 2026-12-22: publish dnacalc.com after every full compile
/// and check). A live site that is not the release goes back to the one before. Only this
/// machine's own web server is asked: what a proxy in front of it does cannot undo a good publish.
fn publish_checked(ws: &Workspace, site: &Site, dir: &Path, nights: &Path) -> Result<(), String> {
    if site.key != "content" {
        return Err("--checked publishes only content".to_owned());
    }
    let refusals = checked_refusals(&pack_record(dir)?, xtask::nightly::read_nights(nights)?.last());
    if !refusals.is_empty() {
        return Err(refusals.join("; "));
    }
    let program = receiver(ws, true)?;
    let status: Value = serde_json::from_str(&run_receiver(&program, &["status", site.key], None)?)
        .map_err(|e| format!("the receiver's status is not JSON: {e}"))?;
    let before = status["current"].as_str().map(str::to_owned);
    let record = read(&ws.root.join(PUBLISHED_FILE))?;
    publish(ws, site, dir, true)?;
    let failures = match verify(ws, site, &format!("https://{}/", site.host), Some(dir), true) {
        Ok(failures) => failures,
        Err(e) => vec![e],
    };
    if failures.is_empty() {
        return Ok(());
    }
    write(&ws.root.join(PUBLISHED_FILE), &record)?;
    let release = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let back = match &before {
        Some(before) => run_receiver(
            &program,
            &["rollback", site.key, before, "--if-current", &release],
            None,
        )
        .map(|_| format!("the site is back on {before}")),
        None => Err("there is no release to go back to".to_owned()),
    };
    Err(format!(
        "the live site is not the release ({}); {}",
        failures.join("; "),
        back.unwrap_or_else(|e| format!("GOING BACK FAILED: {e}"))
    ))
}

/// What published.json says about the browser check a release had.
fn smoke_state(pack: &Value) -> &'static str {
    if pack["smoke"]["passed"] == json!(true) {
        "passed"
    } else if pack["quick"]["passed"] == json!(true) {
        "quick smoke passed (nightly build)"
    } else {
        "pending at publish (--before-smoke)"
    }
}

fn publish(ws: &Workspace, site: &Site, dir: &Path, before_smoke: bool) -> Result<(), String> {
    let program = receiver(ws, true)?;
    let pack = pack_record(dir)?;
    let refusals = refusals(&pack, before_smoke);
    if !refusals.is_empty() {
        return Err(refusals.join("; "));
    }
    let tar = dir
        .parent()
        .unwrap_or(Path::new("."))
        .join(pack["tar"]["file"].as_str().unwrap_or_default());
    if sha256_hex(&read(&tar)?) != pack["tar"]["sha256"].as_str().unwrap_or_default() {
        return Err(format!(
            "{} is not the tar pack.json records",
            tar.display()
        ));
    }
    let out = run_receiver(&program, &["publish", site.key], Some(&tar))?;
    print!("{out}");
    // The record of what is live.
    let path = ws.root.join(PUBLISHED_FILE);
    let mut published: Value = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({ "format": "dnacalc-site-published/1", "sites": {} }));
    published["sites"][site.key] = json!({
        "host": site.host,
        "release": pack["release"],
        "commit": pack["commit"],
        "build_json_sha256": pack["build_json_sha256"],
        "tar_sha256": pack["tar"]["sha256"],
        "published_utc": utc_now(),
        "smoke": smoke_state(&pack),
    });
    if before_smoke && smoke_state(&pack).starts_with("pending") {
        println!("SITE published before its smoke passed (--before-smoke): run cargo xtask site smoke {} --release {} and republish a fix if it fails", site.key, dir.display());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    write(&path, &pretty(&published)?)?;
    println!(
        "SITE published {} release {}; recorded in {PUBLISHED_FILE} (commit it); now: cargo xtask site verify {} --url https://{}/ --release {}",
        site.key,
        pack["release"].as_str().unwrap_or_default(),
        site.key,
        site.host,
        dir.display()
    );
    Ok(())
}

fn rollback(ws: &Workspace, site: &Site, release: &str) -> Result<(), String> {
    attended()?;
    let program = receiver(ws, true)?;
    let status: Value = serde_json::from_str(&run_receiver(&program, &["status", site.key], None)?)
        .map_err(|e| format!("the receiver's status is not JSON: {e}"))?;
    let current = status["current"]
        .as_str()
        .ok_or("the host reports no current release")?
        .to_owned();
    let out = run_receiver(
        &program,
        &["rollback", site.key, release, "--if-current", &current],
        None,
    )?;
    print!("{out}");
    println!("SITE {} switched from {current} to {release}", site.key);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_program_has_no_list_of_names() {
        let header = &b"\0asm\x01\0\0\0"[..];
        let (code, names, producers) = (&b"\x0a\x02\x01\x00"[..], &b"\x00\x07\x04name\x01\x00"[..], &b"\x00\x05\x04abcd"[..]);
        let all = [header, code, names, producers].concat();
        assert_eq!(without_names(&all), Some([header, code, producers].concat()));
        assert_eq!(without_names(&all[..all.len() - 1]), None);
        assert_eq!(without_names(b"<html></html>"), None);
    }

    #[test]
    fn the_record_names_the_smoke_that_passed() {
        assert_eq!(smoke_state(&json!({ "smoke": { "passed": true } })), "passed");
        assert!(smoke_state(&json!({ "quick": { "passed": true } })).starts_with("quick smoke passed"));
        assert!(smoke_state(&json!({ "quick": { "passed": false } })).starts_with("pending"));
    }

    #[test]
    fn a_direct_request_goes_to_this_machine_under_the_sites_name() {
        let to = |url: &str| to_this_machine(url).unwrap();
        assert_eq!(to("https://dnacalc.com/build.json"), "dnacalc.com:443:127.0.0.1");
        assert_eq!(to("http://dnacalc.com"), "dnacalc.com:80:127.0.0.1");
        assert_eq!(to("http://dnacalc.com:8080/a"), "dnacalc.com:8080:127.0.0.1");
        assert!(to_this_machine("dnacalc.com").is_err());
    }

    #[test]
    fn before_smoke_waives_only_the_smoke_refusal() {
        let pack = json!({ "dirty": true, "include_drafts": false, "smoke": { "passed": false } });
        assert_eq!(refusals(&pack, false).len(), 2);
        assert_eq!(
            refusals(&pack, true),
            vec!["the release was packed from a tree with changes".to_owned()]
        );
        let clean = json!({ "dirty": false, "include_drafts": false, "smoke": { "passed": false } });
        assert!(refusals(&clean, true).is_empty());
        assert_eq!(refusals(&clean, false).len(), 1);
    }

    #[test]
    fn the_nightly_build_publishes_only_the_newest_green_commit_after_its_quick_smoke() {
        let night = |result: &str| xtask::nightly::Night {
            commit: "6972ab670".into(),
            result: result.into(),
            ..Default::default()
        };
        let pack = json!({ "commit": "6972ab670aaa", "quick": { "passed": true } });
        assert!(checked_refusals(&pack, Some(&night("green"))).is_empty());
        assert_eq!(checked_refusals(&pack, Some(&night("red"))).len(), 1);
        assert_eq!(checked_refusals(&pack, None).len(), 1);
        let other = json!({ "commit": "0c9c7fe06aaa", "quick": { "passed": false } });
        assert_eq!(checked_refusals(&other, Some(&night("green"))).len(), 2);
    }

    #[test]
    fn the_quick_smoke_groups_exist() {
        for name in QUICK_GROUPS {
            assert!(
                APPS.iter().any(|app| app::has_group(app, name)),
                "no smoke group {name}"
            );
        }
    }

    /// Native-only: the site's page rewriting, a packaging step that runs on the build machine.
    #[test]
    fn an_app_page_links_its_scripts_icons_and_manifest_under_the_asset_prefix() {
        let page = app_page(
            [
                r#"<link rel="stylesheet" href="app.css">"#,
                r#"<link rel="icon" href="favicon.ico" sizes="16x16 32x32 48x48">"#,
                r#"<link rel="icon" href="dna-calc.svg" type="image/svg+xml">"#,
                r#"<link rel="apple-touch-icon" href="apple-touch-icon.png">"#,
                r#"<link rel="manifest" href="manifest.json">"#,
                r#"<script type="module" src="boot.js"></script>"#,
            ]
            .concat(),
            "/assets/0123",
        )
        .unwrap();
        for name in [
            "app.css",
            "favicon.ico",
            "dna-calc.svg",
            "apple-touch-icon.png",
            "manifest.json",
        ] {
            assert!(
                page.contains(&format!(r#"href="/assets/0123/{name}""#)),
                "{name}: {page}"
            );
        }
        assert!(page.contains(r#"src="/assets/0123/boot.js""#));
        let early = app_page(include_str!("../../../apps/dna-calc-preview/web/index.html").to_owned(), "/a").unwrap();
        for name in ["calcforms.js", "dna-calc-preview-web.js"] {
            assert!(early.contains(&format!(r#"href="/a/{name}""#)), "{name}: {early}");
        }
        // Pages without icons (the classic preview) keep working.
        let plain = r#"<link href="app.css"><script src="boot.js"></script>"#;
        assert!(app_page(plain.into(), "/a").is_ok());
    }

    /// Native-only: exercises the Cargo text/metadata boundary used during local packaging.
    #[test]
    fn notices_use_target_packages_even_when_metadata_contains_native_jit_features() {
        let page = json!({"name":"page","version":"1.0.0"});
        let worker = json!({"name":"worker","version":"1.0.0"});
        let normal = json!({"name":"normal","version":"2.0.0"});
        let native = json!({"name":"cranelift-assembler-x64","version":"0.133.3"});
        let packages = BTreeMap::from([
            ("page".into(), &page),
            ("worker".into(), &worker),
            ("normal".into(), &normal),
            ("native".into(), &native),
        ]);
        let seen = notice_packages(&packages, "page v1.0.0 (/workspace/page)\nnormal v2.0.0\nworker v1.0.0 (/workspace/worker)\nnormal v2.0.0 (*)\n").unwrap();
        assert_eq!(
            seen,
            BTreeSet::from(["page".into(), "worker".into(), "normal".into()])
        );
        assert!(notice_packages(&packages, "unknown v1.0.0").is_err());
        assert!(notice_packages(&packages, "").is_err());
        let mut ambiguous = packages;
        ambiguous.insert("other-source".into(), &normal);
        assert!(notice_packages(&ambiguous, "normal v2.0.0").is_err());
    }

    /// Native-only: runs cargo on this workspace. The publish of 2026-12-23 stopped after its
    /// builds on a crate without a licence; the ordinary check finds that here.
    #[test]
    fn every_crate_in_the_site_has_a_notice() {
        let ws = Workspace::load(&crate::corpus::repository_root()).unwrap();
        let text = notices(&ws, &site_apps(&site("content").unwrap())).unwrap();
        assert!(text.contains("Part 2. Crates compiled into the modules"));
        assert!(!text.contains("no licence expression"));
        // It ships no licence file; its notice is the text that its sister crates carry.
        let with_text = text.split("Part 2.").nth(1).unwrap();
        assert!(with_text.matches("cranelift-assembler-x64 ").count() >= 2);
        assert!(with_text.contains("LLVM Exceptions to the Apache 2.0 License"));
    }

    /// Native-only: reads the repository's own snippet from the file system.
    #[test]
    fn the_snippet_gives_each_path_its_headers() {
        let text = include_str!("../../../deploy/caddy/headers.caddy");
        let headers = SiteHeaders::parse(text).unwrap();
        let names = |path: &str| -> Vec<String> {
            headers
                .for_path(path)
                .into_iter()
                .map(|(n, v)| format!("{n}: {v}"))
                .collect()
        };
        let page = names("/");
        assert!(page.iter().any(|h| h.starts_with(
            "Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval';"
        )));
        let fresh = "Cache-Control: no-cache, no-transform".to_owned();
        assert!(page.contains(&fresh));
        let asset = names("/assets/0123456789abcdef/boot.js");
        assert!(asset.contains(&"Cache-Control: public, max-age=31536000, immutable".to_owned()));
        assert!(asset.contains(&"X-Content-Type-Options: nosniff".to_owned()));
        // The page is isolated, and an add-in's Worker has a policy of its own instead of the pages'.
        for path in [&page, &asset] {
            assert!(path.contains(&"Cross-Origin-Opener-Policy: same-origin".to_owned()));
            assert!(path.contains(&"Cross-Origin-Embedder-Policy: require-corp".to_owned()));
            assert_eq!(path.iter().filter(|h| h.starts_with("Content-Security-Policy:")).count(), 1);
        }
        let addin = names("/assets/0123456789abcdef/browser_worker.js");
        let policies: Vec<_> = addin.iter().filter(|h| h.starts_with("Content-Security-Policy:")).collect();
        assert_eq!(policies, ["Content-Security-Policy: default-src 'none'; script-src 'unsafe-eval' blob:"]);
        assert!(addin.contains(&"Cross-Origin-Embedder-Policy: require-corp".to_owned()));
        // One answer for each file: another origin may load only a task pane's frame, whose sandbox makes it one.
        for (path, own) in [(&page, true), (&asset, true), (&addin, true), (&names("/assets/0123456789abcdef/office-frame.html"), false)] {
            let policies: Vec<_> = path.iter().filter(|h| h.starts_with("Cross-Origin-Resource-Policy:")).collect();
            assert_eq!(policies, [if own { "Cross-Origin-Resource-Policy: same-origin" } else { "Cross-Origin-Resource-Policy: cross-origin" }]);
        }
        // A task pane's frame is cut off from the page that shows it, and only that page can show it.
        let pane = names("/assets/0123456789abcdef/office-frame.html");
        let policies: Vec<_> = pane.iter().filter(|h| h.starts_with("Content-Security-Policy:")).collect();
        assert_eq!(policies.len(), 1);
        for part in ["sandbox allow-scripts allow-forms;", "default-src 'none';", "frame-ancestors 'self'"] {
            assert!(policies[0].contains(part), "{part}");
        }
        assert!(names("/sample.xlsx").contains(&fresh));
        assert!(!asset.contains(&fresh));
        assert!(SiteHeaders::parse("header {\n X-A \"1\"\n}\n@a {\n path /a\n").is_err());
        assert!(SiteHeaders::parse("header {\n X-A \"1\"\n}\n@a {\n method GET\n}").is_err());
        // The engine is compressed with the scripts (dc-iopjy: 24 MB went out uncompressed).
        assert!(headers.compresses("application/wasm"));
        assert!(headers.compresses("text/javascript; charset=utf-8"));
        assert!(headers.compresses("application/javascript"));
        assert!(!headers.compresses("image/png"));
        assert!(SiteHeaders::parse("encode zstd gzip {\n match {\n header X-A 1\n }\n}\nheader {\n X-A \"1\"\n}").is_err());
        assert!(SiteHeaders::parse("encode zstd gzip {\n match {\n").is_err());
        assert!(SiteHeaders::parse("header {\n  X-A \"1\"\n").is_err());
        assert!(SiteHeaders::parse("header X-A \"1\"").is_err());
        assert!(SiteHeaders::parse("header {\n X-A 1\n}").is_err());
        assert!(SiteHeaders::parse("@a path /x*y*\nheader {\n X-A \"1\"\n}").is_err());
        assert!(SiteHeaders::parse("@a host x\nheader {\n X-A \"1\"\n}").is_err());
    }

    /// Native-only: writes a home and a checkout under the temporary folder.
    #[test]
    fn publish_uses_only_the_checkouts_own_receiver() {
        let base = std::env::temp_dir().join(format!("site-receiver-{}", std::process::id()));
        let (home, root) = (base.join("home"), base.join("root"));
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::create_dir_all(root.join("deploy/host")).unwrap();
        fs::write(
            root.join(RECEIVER_SOURCE),
            b"#!/usr/bin/env python3\n# v2\n",
        )
        .unwrap();
        let missing = installed_receiver(&home, &root, true).unwrap_err();
        assert!(missing.contains("no receiver at"), "{missing}");
        fs::write(home.join(RECEIVER), b"#!/usr/bin/env python3\n# v1\n").unwrap();
        let stale = installed_receiver(&home, &root, true).unwrap_err();
        assert!(stale.contains("is not this checkout's"), "{stale}");
        assert_eq!(
            installed_receiver(&home, &root, false).unwrap(),
            home.join(RECEIVER)
        );
        fs::copy(root.join(RECEIVER_SOURCE), home.join(RECEIVER)).unwrap();
        assert_eq!(
            installed_receiver(&home, &root, true).unwrap(),
            home.join(RECEIVER)
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// Native-only: the archive is checked byte by byte, no browser involved.
    #[test]
    fn tar_entries_are_ustar_with_fixed_owner_and_time() {
        let tar = tar(
            &[
                ("r/".to_owned(), None),
                ("r/a.txt".to_owned(), Some(b"hello".to_vec())),
            ],
            1_700_000_000,
        )
        .unwrap();
        assert_eq!(tar.len(), 512 + 512 + 512 + 1024);
        assert_eq!(&tar[0..2], b"r/");
        assert_eq!(tar[156], b'5');
        assert_eq!(&tar[512 + 124..512 + 135], b"00000000005");
        assert_eq!(&tar[512 + 257..512 + 262], b"ustar");
        assert_eq!(&tar[1024..1029], b"hello");
        let sum: u32 = tar[512..1024]
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    u32::from(*b)
                }
            })
            .sum();
        assert_eq!(&tar[512 + 148..512 + 154], format!("{sum:06o}").as_bytes());
        assert_eq!(compact_utc("2026-10-29T10:15:00Z"), "20261029T101500Z");
    }
}
