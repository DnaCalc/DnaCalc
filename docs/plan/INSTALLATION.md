# Installation: the routes, one by one (dc-iqu0m.1)

Draft for the owner, 2026-12-02. This is the plan for how DNA Calc and the Formula Explorer reach a
user's machine: a signed Windows installer, a plain unzip download, winget, Linux packages, and the
seams kept ready for macOS. It builds on [apps/PACKAGING.md](../../apps/PACKAGING.md) (what the
packaging commands do), [WINDOWS_INSTALLERS.md](WINDOWS_INSTALLERS.md) (why per-user MSI by wixl)
and [RELEASES.md](RELEASES.md) (versions, streams, who publishes). It does not repeat them.

Nothing in this plan is published, signed or submitted by an agent. Agents build unsigned files and
their hash manifests. The owner signs with `tools/release/sign.ps1` (section 7) and publishes.

The owner's open questions, each with a recommendation, are in section 9. Child beads per route are
filed after the answers (section 8 lists them).

## 1. What ships today

| Route | State on 2026-12-02 | Built by | Missing |
|---|---|---|---|
| Windows per-user MSI | Two unsigned MSIs build on Linux: `DNA-Calc-<v>-win-x64.msi` (25.3 MB at 0.1.0) and `DNA-OneCalc-<v>-win-x64.msi` (40.3 MB), with `Install.ps1`, `installer-manifest.json`, `SHA256SUMS` | `cargo xtask package installer` | A signature; an install, upgrade and uninstall on a clean Windows machine (dc-fk66.3, open) |
| Windows unzip | `DNA-Calc-<v>-win-x64.zip`, `DNA-OneCalc-<v>-win-x64.zip` and `package-manifest.json` | `cargo xtask package onecalc` | A signature on the files inside; a portable mode (settings go to `%LOCALAPPDATA%` today) |
| winget | Draft manifests for 0.2.0 in `packaging/winget/` (this commit); `winget validate` accepts both | hand-written | A signed MSI at a public URL; the owner's pull request to `microsoft/winget-pkgs` |
| Linux runner | `dnacalc-<v>-linux-x64.tar.gz` and `dnacalc_<v>_amd64.deb` (needs only glibc 2.31; `dnacalc serve` shows the workbook page in a browser) | `deploy/linux/package.sh` | Checksums and a signature beside the files; a menu entry; no desktop shell (the shell is WebView2-only) |
| macOS | Nothing | - | Everything; section 6 lists the seams |
| Web | dnacalc.com and onecalc.dnacalc.com | `cargo xtask site pack` | Not an installation route; listed for completeness |

Runtime dependencies of the Windows apps: the Microsoft Edge WebView2 Runtime (Evergreen), and
nothing else. The C runtime is linked statically, the pages are embedded in the executables, and
`XLCALL32.DLL` (our own shim for XLL add-ins) ships beside them. CalcVBA is inside the executables.

Three per-user data folders exist today, with two spellings:

| Folder | Holds | Override |
|---|---|---|
| `%LOCALAPPDATA%\DNA OneCalc` | Formula Explorer settings, recent files, its WebView2 profile | `--data-dir`, `DNACALC_WEBVIEW2_DATA` |
| `%LOCALAPPDATA%\DNA Calc\webview2` | DNA Calc's WebView2 profile | `DNACALC_WEBVIEW2_DATA` |
| `%LOCALAPPDATA%\DnaCalc` | macro security: the default (`macro-security.txt`), and what was chosen for single workbooks (`workbooks.json`) and add-ins (`addins.json`) | `DNACALC_SETTINGS_DIR` |

`DNACALC_TIMER_LOG` names a file in which DNA Calc for Windows records when the timer that drives
calculation is silent, stopped or started again, and how far each calculation is (dc-00fy5). Without
it no log is written.

Unifying them costs little before the first release and a migration after it. Section 3 proposes one
function that decides the data root; the portable mode and the macOS seam both need it.

Every product says version 0.3.0 since 26 December 2026.

## 2. Route (a): the signed Windows installer

**Keep what is built:** per-user MSI made with wixl on Linux, installed without administrator rights
into `%LOCALAPPDATA%\Programs`, Start menu shortcut, "Open with" entries that never take the default
from Excel, `MajorUpgrade`, settings kept through upgrade and uninstall. WINDOWS_INSTALLERS.md
gives the reasons and the comparison with WiX 7 and MSIX. Nothing here reopens that choice.

**Recommendation: one installer.** Today the Formula Explorer MSI already carries
`dna-calc-desktop.exe` as its companion ("Open in DNA Calc"), so the two MSIs install the same 68 MB
executable twice. One MSI named **DNA Calc** would install:

- `dna-calc-desktop.exe`, `dna-onecalc-desktop.exe`, `XLCALL32.DLL`, `README.txt`, `LICENSE` in
  `%LOCALAPPDATA%\Programs\DnaCalc`;
- two Start menu shortcuts: "DNA Calc" and "DNA Calc - Formula Explorer";
- both sets of "Open with" entries (.xlsx .xlsm .xlsb for DNA Calc; .xll .xlam for the Formula Explorer).

Its size is about that of today's Formula Explorer MSI (40 MB), because that MSI already holds both
executables. It keeps DNA Calc's UpgradeCode and lists the Formula Explorer's UpgradeCode as a
related product, so it removes a separately installed Formula Explorer from a test machine. The user
sees one download, one entry in Installed apps, one winget package and one version. The owner signs
one MSI instead of two. The Formula Explorer on its own stays available as the unzip download
(route b) and on the web. This fits how the product is described: the Formula Explorer is also a tool
inside DNA Calc.

The cost: someone who wants only DNA Calc downloads about 40 MB instead of 25 MB. For someone who
wants only the Formula Explorer nothing changes.

**WebView2 bootstrap.** Unchanged for the first preview: the MSI has a launch condition on the
documented runtime registry keys and no custom action; `Install.ps1` beside it downloads Microsoft's
Evergreen bootstrapper, checks its Microsoft signature, installs it and then starts the MSI.
Windows 11 includes the runtime. How often a Windows 10 machine lacks it is not measured (dc-fk66.3
records it). `sign.ps1` signs `Install.ps1` too, so it runs under the RemoteSigned policy without
`-ExecutionPolicy Bypass`. If the clean-machine test shows the missing runtime is common, the next
step is a small signed `Setup.exe` (Rust, native-only) that does what `Install.ps1` does; not before.
winget installs the runtime itself (section 4).

**Upgrade.** Another build's MSI removes the installed build and installs, with no elevation; an
earlier release is refused with a message. The MSI version is `0.MINOR.PATCH.BUILD` (BUILD: the
commit count) and ProductCodes are derived from product and that version, so one build is one
product (dc-75bbr). Settings are untouched.

**Uninstall.** Settings > Apps, or `msiexec /x`. Program files, shortcuts and HKCU registry values
go; the data folders stay, as the READMEs say. Recommendation: keep that, and name the folders in
the README so a user can delete them.

**Before the first signed release (work for a Linux lane, section 8):**
1. Merge the two `.wxs` files into one product if the owner agrees (question 1).
2. Set the MSI `Manufacturer` to the name on the certificate ("DNA Kode"), which it is since 1 January 2027;
   Installed apps and winget show this field next to the signer's name.
3. The Windows version resource: `ProductVersion` from the workspace version, `FILEVERSION` kept at
   16.0.0.1 until the add-in sets are run with a changed resource (RELEASES.md section 3).
4. The clean-machine test, dc-fk66.3, on the MSI the owner will sign.

**SmartScreen.** A new signed download still shows "Windows protected your PC" until the certificate
has built reputation with Microsoft; signing makes the publisher name appear and lets reputation
accumulate on the certificate instead of on each file. Whether an EV certificate still skips that
wait is not established here (question 3). The release notes should tell preview users what the
prompt looks like and that the publisher shown must be DNA Kode.

## 3. Route (b): the unzip download

**Keep:** the two zips, each a folder that runs from anywhere with no installer and no registry
entry of ours. The files inside are signed by the owner (`sign.ps1` signs the folders, then rebuilds
the zips from them); a zip has no signature of its own, so its SHA-256 is published in `SHA256SUMS`.

**Portable mode, proposed.** When a marker file named `portable.txt` lies beside the executable, all
data goes to a `Data` folder beside the executable instead of `%LOCALAPPDATA%`:

| With the marker | Location |
|---|---|
| Formula Explorer settings and recent files | `<folder>\Data\OneCalc` |
| DNA Calc settings (macro security) | `<folder>\Data\Calc` |
| WebView2 profiles | `<folder>\Data\OneCalc\webview2`, `<folder>\Data\Calc\webview2` |

Rules: an explicit `--data-dir` or environment override still wins; if `Data` cannot be created
(a read-only folder), the app says so and stops instead of falling back silently; the MSI never
installs the marker. The zip ships without the marker and its README says, in two lines, how to turn
portable mode on. Reasons for off by default: the WebView2 Runtime is a machine prerequisite either
way, so the zip is not fully self-contained; and a browser profile on a USB stick is slow.

The change is in three functions that each decide a folder today:
`dna_onecalc_desktop::settings::default_folder`, `dna_calc_desktop::app::default_data_dir` and
`calc_platform_desktop::macro_security::default_folder`. Proposal: one
`calc_platform_desktop::data_root(product)` that all three call, with the order: explicit override,
marker beside `std::env::current_exe()`, the per-user default. That one function is also where the
macOS and Linux desktop defaults go later, and where the three folder names of section 1 become one.
It needs a Rust build and tests, so it is a bead for a Linux lane (section 8), not part of this
commit.

Not measured: whether either app writes a registry value while running (add-in registration, COM).
The portable bead measures it by comparing `HKCU\Software` before and after a session on a test
machine, and the README then states the result.

## 4. Route (c): winget

Draft manifests for both packages are in `packaging/winget/manifests/d/DnaCalc/`, in the
`microsoft/winget-pkgs` layout (three files per package version: version, installer, default locale):

| Package | Identifier | Points at |
|---|---|---|
| DNA Calc | `DnaCalc.DnaCalc` | `DNA-Calc-0.2.0-win-x64.msi` |
| DNA Calc - Formula Explorer | `DnaCalc.FormulaExplorer` | `DNA-OneCalc-0.2.0-win-x64.msi` |

- `InstallerType: msi`, `Scope: user`, x64, with the ProductCode that `cargo xtask package installer`
  derives for version 0.2.0 and the fixed UpgradeCode of each product.
- `Dependencies: Microsoft.EdgeWebView2Runtime`, so winget installs the runtime first and the MSI's
  launch condition passes. A winget user never needs `Install.ps1`.
- **Placeholders:** `InstallerUrl` (an `example.invalid` address) and `InstallerSha256` (64 zeros).
  Both come from the signed release: the URL of the signed MSI and its line in `SHA256SUMS`.
- `winget validate --manifest <folder>` (winget 1.29.380, this machine, 2026-12-02) reports
  "Manifest validation succeeded" for both. That checks the schema only; no install was run.

`DnaCalc.FormulaExplorer` replaces the `DnaCalc.DnaOneCalc` that WINDOWS_INSTALLERS.md section 9
proposed, because OneCalc is the internal name. An identifier cannot be changed once the package is
in the repository, so the owner confirms it before the pull request. With one installer (question 1)
only `DnaCalc.DnaCalc` is submitted and the second draft is deleted.

Steps when a signed release exists: fill the two placeholders, set the version and ProductCode from
`installer-manifest.json`, run `winget validate` and `winget install --manifest <folder>` on a test
machine, then the owner opens the pull request to `microsoft/winget-pkgs`. Microsoft's validation
pipeline installs the package on its own machines; a first submission also gets a manual review.
Later versions are a new folder per version; `cargo xtask release notes` can write it from the
installer manifest (a follow-up, not built).

winget needs a public HTTPS URL whose bytes never change. That is question 2.

## 5. Route (d): Linux

**Today:** two packages, the runner and the app with its own window (below), published as
[linux-v0.3.0](https://github.com/DnaCalc/DnaCalc/releases/tag/linux-v0.3.0) with an unsigned `SHA256SUMS`. For the runner, `deploy/linux/package.sh` builds an x86-64 executable that needs only glibc 2.31 and
packs it as `dnacalc-<v>-linux-x64.tar.gz` and `dnacalc_<v>_amd64.deb` (`/usr/bin/dnacalc`, licence
and notices under `/usr/share/doc/dnacalc`). `dnacalc serve` carries the workbook page and opens it
in the user's browser on 127.0.0.1. Add-ins built for Linux load; Windows ones do not
([docs/guide/LINUX.md](../guide/LINUX.md)).

**Next, small steps:**
1. A detached signature of `SHA256SUMS` made by the owner (GPG or
   minisign; the Sectigo certificate is for Authenticode and does not apply here). The key to use
   is the owner's choice.
2. The `~dev` version mapping for the .deb (RELEASES.md section 9).

**AppImage, an option:** for the runner it adds nothing, because the executable already is
one file that runs on any x86-64 distribution. An AppImage could carry the app with
its window for users without `apt`, but would have to bring WebKitGTK with it. Recommendation: offer it only if someone asks;
the tarball and the .deb cover the first preview.

**With its own window** (dc-icq4.3, 2026-12-24): `deploy/linux/package-desktop.sh` makes
`dna-calc_<v>_amd64.deb` and `dna-calc-<v>-linux-x64.tar.gz`. They need the system's GTK 3 and
WebKitGTK 4.1, so the build machine is the oldest system they run on (Ubuntu 24.04 today). They install
beside the `dnacalc` runner. AppImage or Flatpak are the routes for other distributions. An apt repository, an .rpm and an arm64 build are added on demand; none is
planned now.

## 6. Route (e): macOS, seams only

[MAC_PLAN.md](MAC_PLAN.md) has the steps, packaging and signing included (2026-12-24).

No Mac work now. What keeps the door open:

1. **One crate owns the platform.** Windows, web view, file dialogs and HTTP are in
   `platform/calc-platform-desktop`, which has no product dependency. A macOS backend (WKWebView)
   is a second implementation there; the two desktop apps do not change shape.
2. **One function decides the data folder** (section 3). On macOS it returns
   `~/Library/Application Support/DNA Calc`.
3. **Names.** Downloads follow the existing pattern: `DNA-Calc-<v>-macos-arm64.dmg` (or
   `-universal`). Bundle `DNA Calc.app` with `Contents/MacOS/dna-calc-desktop`,
   `Contents/Resources`, `Info.plist`; bundle identifier `com.dnakode.dnacalc`.
4. **Signing is separate.** macOS needs an Apple Developer ID certificate (Apple Developer Program
   membership), the hardened runtime, notarisation with `notarytool` and stapling. The Sectigo
   certificate does not apply. This is an owner step of the same kind as `sign.ps1`.
5. **What will not exist there:** Windows `.xll` files and COM. Add-ins recompiled for the Mac, CalcVBA
   and the engine are portable ([MACOS_POLICY.md](../design/MACOS_POLICY.md)).
6. **Cheapest first presence:** the `dnacalc` runner for `aarch64-apple-darwin`, with `serve`, as a
   tarball. It needs a Mac or a macOS build machine (the Apple SDK), which the project does not
   have; GitHub's Macs test and don't release (`docs/maintenance/EVERY_SYSTEM.md`). A Homebrew formula is to macOS what winget is to Windows.

## 7. Signing: what the owner runs

`tools/release/sign.ps1` is for the owner, on Windows, in an interactive console. It refuses to run
in an agent session. It uses the certificate in the owner's `CurrentUser\My` store (a token's
certificate appears there while the token is plugged in), chosen by `-Thumbprint` or by `-Subject`
(default "DNA Kode"); it shows the certificate and asks for a typed yes. It never names a key file
and never takes a password or PIN: the token or the store prompts for those. Signatures are SHA-256
with an RFC 3161 timestamp from `http://timestamp.sectigo.com`, so they stay valid after the
certificate expires.

| Step | Where | Command | What happens |
|---|---|---|---|
| 0 | Linux (agent) | `cargo xtask package onecalc --out <package>` | Unsigned folders, zips, `package-manifest.json`. The agent gives the owner the folder and its hashes. |
| 1 | Windows (owner) | `sign.ps1 -Phase Payload -PackageDir <package>` | Checks every file against `package-manifest.json`. Signs `dna-calc-desktop.exe`, `dna-onecalc-desktop.exe` and `XLCALL32.DLL` (a file that is in both folders is signed once and copied). Writes the signed sizes and SHA-256 into `package-manifest.json`. Rebuilds the zips from the signed folders. |
| 2 | **Linux** | `cargo xtask package installer --package <package> --out <installer>` | wixl does not run on Windows. Verifies the signed files against the updated manifest and builds the MSIs, `Install.ps1`, `installer-manifest.json`, `SHA256SUMS`. |
| 3 | Windows (owner) | `sign.ps1 -Phase Msi -PackageDir <package> -InstallerDir <installer>` | Checks the MSIs were built from this signed package. Signs both MSIs and `Install.ps1`. Writes their signed hashes into `installer-manifest.json` (`signed: true`, the signer). Copies the zips beside them and regenerates `SHA256SUMS`. |
| 4 | Windows (owner) | publish | `<installer>` is the release folder. Its digests and signer go into the release notes (RELEASES.md sections 6 and 7). |

The executables are signed before the MSI is built so that the installed files carry a signature,
not only the installer. Both phases can be run again after an interruption: a file already signed by
the chosen certificate is left as it is.

What has been checked: the script parses under Windows PowerShell 5.1 and PowerShell 7.6; its
helper functions (hash rows, manifest rewrite without a byte-order mark, zip rebuild, `SHA256SUMS`)
were run on stand-in files under both and the outputs verified with Python. **The signing functions
have never run**: no agent has a certificate. The first real run is the owner's, best done on a 0.1.0
package before the release day. If the certificate is a cloud service instead of a store
certificate, the `signtool sign` line in `Invoke-Sign` takes that service's arguments; the order of
the steps stays the same.

## 8. Work after the owner's answers

One child bead of dc-iqu0m per route, filed once section 9 is answered:

| Bead to file | Content | Needs |
|---|---|---|
| One installer | Merge the two `.wxs` into one product; Manufacturer; version resource; update PACKAGING.md and `Install.ps1 -Product` | Answer 1; a Linux lane (Rust and wixl) |
| Portable mode | `calc_platform_desktop::data_root`, the marker, the README lines, the registry measurement | Answer 4; a Linux lane, then a Windows test |
| First signed preview | Run sections 7 and RELEASES.md section 7 end to end at 0.2.0 | Answers 2, 3, 5; dc-fk66.3 passed |
| winget submission | Fill the drafts from the signed release; test `winget install --manifest`; the owner's pull request | A published signed MSI |
| Linux preview files | `SHA256SUMS`, signature, menu entry with `serve --open` | The owner's signing key choice |
| Update notice | Section 9, question 6 | Answer 6 |

Already open and unchanged: dc-fk66.3 (clean-machine install test), dc-fk66.4 (release notes and
downloads page), dc-ysl.2 (third-party notices).

## 9. Questions for the owner

Each has a recommendation. On 30 December 2026 the releases had settled 1, 2, 5 and 6; 3 and 4 are open.

**1. One installer or two?** Settled: one, DNA Calc, is published (windows-v0.3.0.20825).
Recommendation: **one**, "DNA Calc", installing both applications with two Start menu entries
(section 2). The Formula Explorer alone stays available as a zip and on the web. Two MSIs mean two
signatures, two winget packages and the same 68 MB executable installed twice.

**2. Where do the downloads live?** Settled: on GitHub's releases page, one release per version and system.
Recommendation: **dnacalc.com, under a path per version** (`/downloads/0.2.0/...`), as RELEASES.md
section 4 already proposes: the origin and its publish route exist, the files never change once
placed, and rollback is a link change. Mirror the same files as **GitHub Release assets** on the
signed tag if and when the repository is public; winget and the update notice can then use either.
R2 stays for evidence, not for public downloads.

**3. Which certificate: token, cloud or file, and OV or EV?**
This is a question about what you hold. `sign.ps1` assumes a certificate visible in your Windows
certificate store, which is what a USB token gives. Recommendation: **use the Sectigo certificate
you have, on its token, as it is.** A file certificate (.pfx) should be imported into the store once
as non-exportable rather than kept as a file the script points at; certificate authorities have
issued new code-signing certificates only on hardware or cloud keys since mid-2023, so a file is
likely only if the certificate is older. OV or EV: do not buy EV for this. Reports since 2024 say EV
no longer skips SmartScreen's reputation wait; that is not verified here, so check Microsoft's
current statement before paying for an upgrade. If the token makes you type the PIN for each of the
six signatures, its client software usually has a single-logon setting.

**4. Portable mode?**
Recommendation: **yes, by marker file, off by default** (section 3): `portable.txt` beside the
executable sends all data to `Data\` beside it. The zip ships without the marker.

**5. The first version number?** Settled: the first public Windows and Linux previews are 0.3.0.
Recommendation: **0.2.0**, as RELEASES.md section 3 says: the 2026-11-09 sites stay recorded as
0.1.0 dev builds, and master moves to 0.2.1-dev afterwards. The draft winget manifests use 0.2.0.

**6. Update notices?** Answered by the owner on 26 December 2026: DNA Calc updates itself, through a small updater of our own, with
a button in the title bar. [APP_UPDATES.md](../architecture/APP_UPDATES.md) has the design and what a release then has to publish.
The owner gave the public keys on 26 December 2026. What was recommended before:

Recommendation: **none inside the app for the first preview.** The downloads page and
`winget upgrade` carry it. For the second preview: at most once a day the app fetches a small static
`latest.json` from the downloads origin and, when a newer version exists, shows one quiet line with
a link in the About box and the status bar. It never downloads or installs anything, sends nothing
but the request itself, can be switched off in settings, and is off in portable mode. Say yes or no
to that design now so the first preview's settings file has the switch from the start.
