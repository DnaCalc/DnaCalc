# Packaged desktop apps

`cargo xtask package onecalc [--out DIR] [--no-zip] [--without-calc] [--target x86_64-pc-windows-msvc]` builds the release folders
(C runtime linked statically, each page embedded in its executable, no console window):

- `DNA-OneCalc/`: `dna-onecalc-desktop.exe`, `dna-calc-desktop.exe` (the companion that "Open in DNA Calc"
  starts), `XLCALL32.DLL`, `README.txt`, `LICENSE`; and `DNA-OneCalc-<version>-win-x64.zip`.
- `DNA-Calc/`: `dna-calc-desktop.exe`, `XLCALL32.DLL`, `DnaCalc.Clock.xll` (the clock of models, for Excel), `DnaCalc.Uncertain.xll` (the function DNACALC.UNCERTAIN, for Excel), `README.txt`, `LICENSE`; and `DNA-Calc-<version>-win-x64.zip`.
- `package-manifest.json`: sizes, SHA-256 of every file and zip, executable imports, commit.

On Linux the Windows executables use `cargo xwin build --release`; on Windows they use `cargo build`
with the same explicit Windows target. See [WINDOWS_CROSS_BUILD.md](../docs/plan/WINDOWS_CROSS_BUILD.md)
for xwin prerequisites and the already accepted SDK licence. Page builds still use the web profile.
Both page and Windows builds explicitly use this workspace's `target` directory, matching the
artifact paths the packager reads even when `CARGO_TARGET_DIR` is inherited from the caller.

`cargo xtask package installer [--out DIR] [--wixl PATH]` builds those folders, then two unsigned
per-user MSIs with wixl, `msibuild` and `msiinfo` (msitools 0.103 or 0.106; the last two beside
`PATH`, or on the search path). To package existing folders without rebuilding, pass `--package DIR`; both folders and their `package-manifest.json` must be present. The command checks
every input size and SHA-256, takes the version and commit from that manifest, and writes:

- `DNA-Calc-<version>-win-x64.msi` and `DNA-OneCalc-<version>-win-x64.msi`;
- `Install.ps1`, the online WebView2 prerequisite installer and per-user MSI launcher;
- `installer-manifest.json` (input hashes, output hashes, version, commit, ProductCodes) and `SHA256SUMS`.

Run `powershell -NoProfile -ExecutionPolicy Bypass -File .\Install.ps1` from a normal, unelevated
64-bit console for unsigned test artifacts (the execution policy applies to that process only).
`-Product DNA-Calc` or `-Product DNA-OneCalc` selects one product; `-RuntimeOnly` checks/installs
WebView2 without installing either app. A missing runtime is downloaded from Microsoft's Evergreen
bootstrapper URL, checked for a valid Microsoft Authenticode signature, installed, then checked again.
This follows [Microsoft's runtime deployment guidance](https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution).
The MSIs themselves check the documented HKCU/HKLM runtime keys and explain how to run the bootstrap
when missing. Uninstall and maintenance do not require the runtime. No MSI custom action downloads code.

DNA Calc - Formula Explorer is distributed in the OneCalc package. The MSIs install in `%LOCALAPPDATA%\Programs\DnaCalc` and `...\DNA OneCalc`, register Start menu
shortcuts and Open-with entries, and appear in Apps and Features. Newer versions replace the installed
program files; settings in `%LOCALAPPDATA%\DNA Calc` and `...\DNA OneCalc` remain through upgrade
and uninstall. Excel's default associations are not changed. The MSI version is `MAJOR.MINOR.PATCH.BUILD`
(BUILD: commit count of the package's commit) and the ProductCode is derived from product and that
version, so each build is its own product and a plain install of a newer build upgrades without
elevation (dc-75bbr). The package's commit must be in this clone's history. MSI timestamps
and PackageCodes can differ between builds; reproducible MSI bytes are not claimed.

These outputs are unsigned. The owner signs payloads first, updates their entries in the package
manifest to the signed bytes, and rebuilds with `--package`; after signing the resulting MSIs, the owner
also updates the MSI hashes in `installer-manifest.json` and regenerates `SHA256SUMS` before distribution.
`Install.ps1` verifies those MSI hashes. Agents do not access signing material. The owner's script for these steps is
`tools/release/sign.ps1` (two phases around the Linux `--package` rebuild; [INSTALLATION.md](../docs/plan/INSTALLATION.md) section 7).

## DNA Calc IDE in DNA Calc's package

`cargo xtask package onecalc --ide <folder>` adds a build of DNA Calc IDE, as its project delivers it, to `DNA-Calc/IDE`, and CalcVBA's
`calcvba-service.exe` and `calcvba-cli.exe` once to `DNA-Calc/CalcVBA`. These two are built from the CalcVBA commit that DNA Calc is built
with. DNA Calc names both to the editor it opens (`CALCVBA_SERVICE`, `CALCVBA_CLI`), or neither where the person has named one of them. `package installer` then puts all of it into DNA Calc's MSI, with a
component for each folder, the IDE's key `HKCU\Software\DNA Calc\IDE` and its line in the Start menu. It takes the place of an IDE that was
installed alone ([ONE_FOLDER.md](../docs/plan/ONE_FOLDER.md)). Uninstalling also removes what an update added to these folders. This needs `msibuild`, which comes with `wixl` or `msitools`.
Neither the MSI nor DNA Calc brings .NET, which the IDE needs. DNA Calc starts `CalcIDE.Loader.exe`
(code_editor.rs has its exit codes), and that one looks for .NET and offers it. A package without `--ide` has neither folder. Signing keeps the signatures that
Microsoft and others have on their libraries in `IDE`, and signs only the files there that have none.

`cargo xtask package onecalc-clean-run --package DNA-OneCalc --work EMPTY --out DIR --x1 X1.xll --x5 X5Native64.xll`
copies the folder to an empty directory outside the repository and drives it (formulas, add-ins, save and
reopen, window place, close prompts, WebView2 missing, DNA Calc started from the folder). Run it through
`tools/excel-session/on-private-desktop.ps1` so no window reaches the desktop in use.

Both executables need the Microsoft Edge WebView2 Runtime and say so, with the download link, when it is
missing. A start-up failure shows a message box instead of silently ending (test flags report on stderr only).
`--version` prints the version. Settings and the browser profile live under `%LOCALAPPDATA%\DNA OneCalc`
and `%LOCALAPPDATA%\DNA Calc\webview2`.

# What an installation's windows show

An installation can decide which views its windows offer, which one opens first, and whether the person may
change that. It says so in one `dna.deployment/1` document:

```json
{
  "schema": "dna.deployment/1",
  "revision": "2026-12",
  "locked": true,
  "arrangement": {
    "schema": "dna.arrangement/1", "id": "app-only", "name": "App only",
    "views": ["app"], "first": "app", "switch": false, "configure": false
  }
}
```

- `locked`: the window offers exactly these views. Nothing the person saved and nothing in a workbook adds to
  them. If none of them can open, the window says so and shows nothing else.
- Without `locked`, the arrangement is where a window starts. A person's own arrangement replaces it only when it
  was made for the same `revision`, so a new revision starts everyone from the installation's again.

Where the document goes:

- **Desktop and `dnacalc serve`:** `dnacalc-deployment.json` beside the executable. Where there is none,
  `--deployment <file>` names one for this start.
- **A web server:** a data block in the page's `index.html`, before the `boot.js` script. Write `<` inside the
  document as `\u003c`.
  `<script type="application/json" id="dna-deployment">…</script>`

A document that cannot be read might have been a lock, so its windows open nothing and show the reason.

The person's own arrangement and views (`dna.workspace/1`) are kept in the WebView2 profile or by the browser for
the page's address. `dnacalc serve` without `--port` picks a new port, which is a new address, at every start: give
it a fixed port to keep them.
