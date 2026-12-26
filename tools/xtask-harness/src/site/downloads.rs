use super::content::{create_directory, markdown, write_page};
use crate::package::{CALC_FOLDER, FOLDER};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

pub(crate) const USAGE: &str = "usage: cargo xtask release notes --manifest <installer-manifest.json> --draft <notes.md> --out <dir>";

const WEBVIEW2: &str = "Both Windows apps need the Microsoft Edge WebView2 Runtime. If the installer reports that the runtime is missing, install Microsoft's Evergreen Runtime and rerun the installer.";
const RELEASES: &str = "https://github.com/DnaCalc/DnaCalc/releases";
/// The version of the published release `linux-v<version>`. Change it when the next one is out, never before.
const LINUX_RELEASE: &str = "0.2.0";
/// The version of the published release `windows-v<version>`, with its build. A site with a new one is published only
/// when that release is out.
const WINDOWS_RELEASE: &str = "0.3.0.20544";
const PENDING: &str = "Windows installer downloads will appear after signing and clean-machine installation verification.";

#[derive(Deserialize)]
struct Manifest {
    version: String,
    commit: String,
    signed: bool,
    signer: Option<String>,
    products: Vec<Product>,
    artifacts: Vec<Artifact>,
}

#[derive(Deserialize)]
struct Product {
    folder: String,
    msi: String,
}

#[derive(Deserialize)]
struct Artifact {
    name: String,
    bytes: u64,
    sha256: String,
}

impl Manifest {
    fn installers(&self) -> Result<Vec<(&'static str, &Artifact)>, String> {
        release_identity(&self.version, &self.commit)?;
        if self.products.len() != 2 {
            return Err("the manifest must list the two Windows products".into());
        }
        [
            (CALC_FOLDER, "DNA Calc"),
            (FOLDER, "DNA Calc - Formula Explorer"),
        ]
        .into_iter()
        .map(|(folder, title)| {
            let mut products = self.products.iter().filter(|p| p.folder == folder);
            let product = products
                .next()
                .ok_or_else(|| format!("missing product {folder}"))?;
            if products.next().is_some()
                || !product.msi.ends_with(".msi")
                || !product
                    .msi
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
                || !product
                    .msi
                    .strip_prefix(folder)
                    .is_some_and(|suffix| suffix.starts_with('-'))
            {
                return Err(format!("invalid installer record for {folder}"));
            }
            let mut artifacts = self.artifacts.iter().filter(|a| a.name == product.msi);
            let artifact = artifacts
                .next()
                .ok_or_else(|| format!("missing artifact {}", product.msi))?;
            if artifacts.next().is_some() {
                return Err(format!("duplicate artifact {}", product.msi));
            }
            Ok((title, artifact))
        })
        .collect()
    }
}

impl Artifact {
    fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        let hash = calc_verdict::sha256_hex(bytes);
        if bytes.len() as u64 != self.bytes || !self.sha256.eq_ignore_ascii_case(&hash) {
            return Err(format!(
                "{} differs from the manifest size or SHA-256",
                self.name
            ));
        }
        Ok(())
    }
}

fn release_identity(version: &str, commit: &str) -> Result<(), String> {
    let parts: Vec<_> = version.split('.').collect();
    if parts.len() != 3
        || !parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        || commit.len() != 40
        || !commit.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("the release needs a numeric version and full Git commit".into());
    }
    Ok(())
}

fn notes_heading(version: &str, commit: &str, draft: &str) -> String {
    format!(
        "# DNA Calc {version} Windows installers\n\nSource commit `{commit}`\n\n{}\n\n## Downloads\n\n",
        draft.trim()
    )
}

fn install_notes(notes: &mut String) {
    let _ = writeln!(
        notes,
        "\n## Installing and uninstalling\n\n{WEBVIEW2}\n\nTo uninstall, open Windows Settings, go to Apps, find the application under Installed apps and select Uninstall."
    );
}

/// The files of the published Linux release, each with its link.
pub(super) fn linux_files() -> String {
    let version = LINUX_RELEASE;
    let mut table = String::from(
        r#"<div class="site-table"><table><thead><tr><th></th><th>Ubuntu and Debian</th><th>Other distributions</th></tr></thead><tbody>"#,
    );
    for (program, deb, tarball) in [
        (
            "The app, in a window: Ubuntu 24.04, Debian 13 or later",
            format!("dna-calc_{version}_amd64.deb"),
            format!("dna-calc-{version}-linux-x64.tar.gz"),
        ),
        (
            "The command line, for scripts: Ubuntu 20.04, Debian 11 or later",
            format!("dnacalc_{version}_amd64.deb"),
            format!("dnacalc-{version}-linux-x64.tar.gz"),
        ),
    ] {
        let _ = write!(table, r#"<tr><th scope="row">{program}</th>"#);
        for file in [deb, tarball] {
            let _ = write!(
                table,
                r#"<td><a href="{RELEASES}/download/linux-v{version}/{file}"><code>{file}</code></a></td>"#
            );
        }
        table.push_str("</tr>");
    }
    let _ = write!(
        table,
        r#"</tbody></table></div><p><a href="{RELEASES}/tag/linux-v{version}">Version {version}, with what to know before you start and the SHA-256 checksums →</a></p>"#
    );
    table
}

/// The published Windows installer with its link.
pub(super) fn windows_files() -> String {
    let version = WINDOWS_RELEASE;
    format!(
        r#"<p><a class="site-button" href="{RELEASES}/download/windows-v{version}/DNA-Calc-{version}-win-x64.msi">Download DNA Calc {version} for Windows</a></p><p><a href="{RELEASES}/tag/windows-v{version}">How to install it, what to know before you start and the SHA-256 checksum →</a></p>"#
    )
}

fn build(manifest_path: &Path, draft: &Path, output: &Path) -> Result<usize, String> {
    let manifest: Manifest = serde_json::from_slice(&super::read(manifest_path)?)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let installers = manifest.installers()?;
    let draft = fs::read_to_string(draft).map_err(|e| format!("{}: {e}", draft.display()))?;
    let heading = format!("DNA Calc {} Windows installers", manifest.version);
    let mut notes = notes_heading(&manifest.version, &manifest.commit, &draft);
    let mut files = Vec::new();
    if manifest.signed {
        let signer = manifest
            .signer
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty() && !name.contains(['\r', '\n']))
            .ok_or("a signed installer manifest needs the verified signer name")?;
        let folder = manifest_path
            .parent()
            .ok_or("installer manifest has no parent directory")?;
        for (product, artifact) in installers {
            let bytes = super::read(&folder.join(&artifact.name))?;
            artifact.verify(&bytes)?;
            let _ = writeln!(
                notes,
                "- [{product}](./{}) for Windows x64. {} bytes. SHA-256 `{}`.",
                artifact.name,
                artifact.bytes,
                artifact.sha256.to_ascii_lowercase()
            );
            files.push((&artifact.name, bytes));
        }
        let _ = writeln!(notes, "\nSigned by {}.", super::content::escape(signer));
    } else {
        let _ = writeln!(notes, "{PENDING}");
    }
    install_notes(&mut notes);
    let directory = output.join("download");
    create_directory(&directory)?;
    for (name, bytes) in &files {
        super::write(&directory.join(name), bytes)?;
    }
    super::write(&directory.join("release-notes.md"), notes.as_bytes())?;
    let contents = format!(
        "{}<footer><a href=\"release-notes.md\">Release notes in Markdown</a></footer>",
        markdown(&notes)
    );
    write_page(&directory, "index.html", &heading, "", &contents)?;
    Ok(files.len())
}

pub(crate) fn run(args: &[String]) -> ExitCode {
    if args.first().map(String::as_str) != Some("notes") || args.len() != 7 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let options: BTreeMap<&str, &Path> = args[1..]
        .chunks_exact(2)
        .map(|pair| (pair[0].as_str(), Path::new(&pair[1])))
        .collect();
    let (Some(manifest), Some(draft), Some(output)) = (
        options.get("--manifest"),
        options.get("--draft"),
        options.get("--out"),
    ) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match build(manifest, draft, output) {
        Ok(files) => {
            println!(
                "RELEASE NOTES {} ({} signed installer files)",
                output.join("download").display(),
                files
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask release notes: {error}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_verification_checks_size_and_digest() {
        let bytes = b"test installer";
        let artifact = Artifact {
            name: "test.msi".into(),
            bytes: bytes.len() as u64,
            sha256: calc_verdict::sha256_hex(bytes),
        };
        assert!(artifact.verify(bytes).is_ok());
        assert!(artifact.verify(b"TEST INSTALLER").is_err());
        assert!(artifact.verify(b"").is_err());
    }
}
