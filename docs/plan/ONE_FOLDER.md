# One folder for DNA Calc, its IDE, CalcVBA and CalcDb (dc-iqu0m)

Written 29 December 2026, last changed 1 January 2027. This is DNA Calc's part of a layout that is agreed with the IDE's project.
**The install locations are not final.** On 1 January 2027 the owner agreed to install below `%LOCALAPPDATA%`, and keeps the exact
locations open until the release: "we might want to revise". **No installer and no update with this layout is published before the owner
has settled them.** The updater never deletes a file, so a folder that goes out under a wrong name stays on people's computers.

The IDE's name was settled on 1 January 2027: people see **DNA Calc IDE**, its files, settings and repository are called **CalcIDE**.

## The layout

```text
%LOCALAPPDATA%\Programs\DnaCalc\
    dna-calc-desktop.exe, XLCALL32.DLL, ...    DNA Calc's own files, at the top
    IDE\        CalcIDE.exe, CalcIDE.Loader.exe, CalcIDE.ScriptRunner.exe, CalcIDE.DebugConsole.exe, ...
    CalcVBA\    calcvba-service.exe, calcvba-cli.exe (up to 0.3.0 at the top)
    CalcDb\     later
```

There are two installers, DNA Calc's with everything and the IDE's own, and only one of them is ever installed. The Start menu has
"DNA Calc" and "DNA Calc IDE", Installed apps one line of these two, with the publisher DNA Kode. DNA Calc keeps the registry key
`HKCU\Software\DNA Calc\DNA Calc`, whose `InstallDir` says that DNA Calc itself is there. The IDE has `HKCU\Software\DNA Calc\IDE`,
whose `InstallDir` is the full path of the folder `IDE`. The Start menu starts `CalcIDE.Loader.exe`.

Settings stay where they are (`platform/calc-platform-desktop/src/folders.rs`). `%LOCALAPPDATA%\DnaCalc` is the settings folder and
not the program's, which is below `Programs`.

### To settle before the release

- the main folder, now `%LOCALAPPDATA%\Programs\DnaCalc`;
- the folders below it, now `IDE`, `CalcVBA` and later `CalcDb`;
- the names for WinGet.

The names of the folders stand in one place, `crates/calc-identity/src/places.rs`, which the installer, the updater and the program read.

### What a later change costs

**Before the first release with this layout**, a small change here and in the IDE's project, and one more run of the trials. Nobody notices:
1. The names in `places.rs`. With another main folder, also new Guids for the components in `deploy/windows/dna-calc.wxs`; the test
   `the_components_belong_to_the_main_folder` fails until they are there. A place outside `%LOCALAPPDATA%\Programs` is more: the
   directories in `dna-calc.wxs`, and `is_in` in `updates.rs`. A folder for all users of a computer is
   another kind of installer, because installing and updating then need an administrator.
2. The trial's own copies: `$folder` and the names in `tools/release/Try-OneFolder.ps1`, `tools/release/Try-WithIde.ps1`,
   `tools/release/stand-ins/`, and the names that tests write out.
3. The IDE's project changes its own installer, and where the IDE looks for CalcVBA.
4. This page, `apps/PACKAGING.md`, `docs/plan/INSTALLATION.md` and the user guide. Then `program.yml`, part `one-folder`, runs again.

**After people have installed it**, a move of the main folder costs what the move from `Programs\DNA Calc` costs now, once more:
- everybody has to run a new installer, because the updater stays in its folder. Who does not stays on the old version;
- the updater gets a third product address, and a last update for the second one, which the owner signs;
- the program has to know one more old folder: for CreateObject, Visual Studio's entries and the state of the old installation;
- what people made themselves breaks: pinned shortcuts, scripts and add-in projects that name the path;
- DNA Calc's installer and the IDE's have to change in step, and every row of the tests on Windows is run again.

Another name for a folder below the main one needs no move, but an update leaves the old folder and its files behind until DNA Calc is
uninstalled or its installer is run, and the program has to prefer the new one.

## What changes, by file

### The program

| File | Change |
|---|---|
| `apps/dna-calc-desktop/src/code_editor.rs` | `IDE`, `CalcIDE.exe` and `CalcIDE.Loader.exe`. Recognize the IDE by the exact names `CalcIDE` and `CalcIDE.Loader`, and by the old ones that start with `dnakode`. `tools` looks in `CalcVBA` |
| the same, `enter_start_menu` | Goes. It is for people who get the IDE by an update, and in the new layout the installer always brings it |
| `apps/dna-calc-desktop/src/macro_editing.rs`, `service_program` | Looks in `CalcVBA` |
| `apps/dna-calc-desktop/src/workshop.rs`, `app/workshop.rs`, `apps/dna-shell/src/workbook/workshop.rs` | The name people see becomes "DNA Calc IDE". The id `dna-kode` stays: it is in people's saved choices, and is not shown |
| `apps/dna-calc-desktop/src/app/macro_tools.rs`, `app/update.rs` | The name in sentences |
| `apps/dna-calc-desktop/src/app/com.rs`, `com_cli.rs` | At a start: when the CreateObject registration that DNA Calc wrote names a program that is no longer there, register this one. Nobody who has not registered gets a registration |
| `apps/dna-calc-desktop/src/visual_studio.rs` | The Workshop wrote DNA Calc's path into `launchSettings.json` of people's projects. An entry that names `Programs\DNA Calc` and has no program there counts as missing, and "Add" writes the new path |
| `docs/user/{macros,workshop,add-ins,README}.md` | Names and paths |

### The updater

| File | Change |
|---|---|
| `platform/calc-update/src/finish.rs`, `in_the_way` | A program that runs in `CalcVBA` is put aside as one beside DNA Calc is today. Else the service, which runs on for up to 15 minutes, holds up "Restart now". The IDE still has to be closed. The caller names such folders, because this crate knows no product |
| `apps/dna-calc-desktop/src/updates.rs` | The product becomes `dnacalc-windows-x64`, a new address for the new layout |
| `platform/calc-update` (`Program`, `finish`, `Place::ready`) | The new program finishes the last update at the old address, so it has to take a list for `dna-calc-windows-x64` as well. Today it refuses a list of another product |
| `apps/dna-calc-desktop/src/app/update.rs` | A DNA Calc that runs from `Programs\DNA Calc` fetches nothing: it shows **New version**, which leads to the download page, as where it may not write |
| `tools/xtask-harness/src/package/update.rs` | The new product, and for the old address DNA Calc's own files without the three folders |
| the same, and `xtask-harness/src/package.rs` | A test that a release has the IDE of the newest release, or says why not |

The state of an installation has its name from the folder (`Place::new`), so the new one begins afresh. DNA Calc removes the state
of `Programs\DNA Calc` once that folder has no program; a prepared update in it can be more than 100 MB.

### The installer

| File | Change |
|---|---|
| `deploy/windows/dna-calc.wxs` | Folder `DnaCalc`, `Manufacturer` "DNA Kode", new component Guids, because the files are in another place. The UpgradeCode `0E59C7BE-CF40-470C-8881-087095B36573` stays for ever |
| the same | Names the IDE's UpgradeCode `EAC504F9-6564-471A-9C0F-CEE5EA919EFF`, so that Windows Installer removes that installation first |
| the same | Must not read `InstallDir` to choose its folder (it does not today) |
| `tools/xtask-harness/src/package/installer.rs` | Folders, "DNA Calc IDE" in the Start menu, the key of the IDE. Moves the removal of the old installation into the transaction, see below. A fork's folder: `of_a_fork` changes "DNA Calc" and would leave `DnaCalc`, so a fork would install into ours |
| `tools/xtask-harness/src/package.rs` | Folders, the option's name, the README |
| `deploy/windows/dna-onecalc.wxs` | Formula Explorer joins DNA Calc's MSI (INSTALLATION.md, section 2), which then also names its UpgradeCode |
| `tools/release/sign.ps1` | Signs in the new folders |
| `packaging/winget` | The identifiers, once the owner has chosen them |
| `apps/PACKAGING.md`, `docs/plan/INSTALLATION.md`, `docs/plan/WINDOWS_INSTALLERS.md` | Say the new layout |

**A failed takeover left nothing, and since 29 December leaves the old version** (`keep_the_old_until_the_new_is_in` in `installer.rs`). wixl
0.103 puts `RemoveExistingProducts` at 1401, before
`InstallInitialize` at 1500: the old installation was gone before the new one started, and did not come back when that failed. wixl does
not know the attribute `Schedule`, so `msibuild` moves the action to 1501. This holds for ordinary updates by MSI too;
`Try-Installer.ps1` tries it. On Windows Server 2025, 29 December, 0.3.0.20544 to a changed copy of 0.3.0.20825: an update that failed near
its end left the old files, registry entries and Start menu line as they were, also with DNA Calc open, and the update itself went
through with DNA Calc open. A silent installation (`/qn`) closes an open DNA Calc without asking. With unsaved changes DNA Calc
asks whether to save, Windows Installer waits half a minute and then updates around it, and the open DNA Calc stays. The next start
offers the changes back (`Try-OpenUpdate.ps1`). wixl does accept a second `Upgrade` element with another product's code, which was read back from an MSI
and not tried on Windows.

**The version has to go up**, to 0.3.1 at least. Windows Installer compares three numbers, so every 0.3.0 is the same version to it: a
0.3.0 of the old layout would replace the new one, and the IDE's installer could not tell a DNA Calc with the IDE from one without.

## The order

1. The owner settles the install locations. The IDE's rename is done and tested on its side.
2. The program, the updater and the installer change here, in one series, with the version. Until it is complete nothing is published.
3. The IDE and DNA Calc are tested together from a package of both.
4. The tests on Windows below pass.
5. The new installer is published, and the download page says that it takes the place of the old one, that pinned shortcuts are made
   again, and that uninstalling DNA Calc also takes the IDE away.
6. The last update at the old address, signed by the owner. It brings nothing but the program that shows **New version**.
7. The first update at the new address, with the next release.

CalcDb can come in a later release: an update may add a folder. DNA Calc then has to write its registry entries at a start, because
an update writes none.

## The tests on Windows

`tools/release/Try-Installer.ps1` runs most of this on GitHub's machines (workflow `program`, part `installer`), without the owner's
computer. It gets the two MSIs and the published 0.3.0.

| Before | Then | What has to be |
|---|---|---|
| nothing | DNA Calc | one line in Installed apps; the files of the layout; a workbook opens; Alt+F11 starts the IDE, which uses `CalcVBA` |
| DNA Calc 0.3.0 with settings, CreateObject registered | DNA Calc | nothing left in `Programs\DNA Calc`; settings there; CreateObject starts the new one after its first start; "Open with", Excel's clock and `InstallDir` name the new folder |
| the IDE | DNA Calc | one line; the IDE's settings there; one Start menu entry for it |
| DNA Calc | the IDE | refused, with "already there" |
| DNA Calc 0.3.0 | the IDE | installs next to it |
| DNA Calc 0.3.0 and the IDE | DNA Calc | one line; nothing left in `Programs\DNA Calc`; the files of the layout |
| DNA Calc, new | DNA Calc 0.3.0 | refused: a newer one is installed |
| the IDE, or 0.3.0 | DNA Calc, made to fail halfway | what was there works as before |
| DNA Calc, the IDE, the service or Excel with our clock open | DNA Calc | what Windows Installer asks; no file of two versions side by side afterwards |
| DNA Calc | uninstall | no program file and no key left; settings there |
| 0.3.0 | the last update at the old address | **New version** leads to the download page; nothing else is fetched |
| DNA Calc, new | an update while the service runs | "Restart now" does not wait for it |
| DNA Calc, new | an update while the IDE is open | asks to close "DNA Calc IDE" |

On Linux, before that: the updater's tests with a program that runs in `CalcVBA`, a list for the old product, and a fork's installer that
does not name `DnaCalc`.

## What is agreed with the IDE's project, 1 January 2027

1. **CalcVBA** in DNA Calc's installer is built from the commit that DNA Calc uses itself. A newer one of the IDE alone is replaced. Tried on
   Windows Server 2025 on 1 January: every file is then DNA Calc's, and none is missing, with `REINSTALLMODE` `amus` in the installer and
   also without it. Each component has a registry value as its key, so Windows Installer does not skip one for a newer file. The setting stays as a safeguard.
   CalcVBA's service runs on for up to 15 minutes after the IDE is closed. Tried the same evening with a stand-in without a window: a silent
   installation (`/qn`) closes it and every file is then DNA Calc's; a double-click on the MSI asks the person whether to close it.
2. **`InstallDir`** in the IDE's key is the full path of the folder `IDE`. DNA Calc's installer writes it (5000) after the IDE alone is removed
   (1501), which takes the key away. Tried too: the key is there afterwards. Folders in the MSI end with a backslash.
3. **The first version** of the new layout is 0.3.1 at least. The IDE's own installer stops where DNA Calc
   has brought the IDE. It sees that by the value `IdeShortcut` (1) in `HKCU\Software\DNA Calc\DNA Calc`, and not by the version, because a
   package without `--ide` makes an installer without the IDE. So this value keeps its name and place. Changed on the evening of 1 January, when the owner chose to publish both installers from the start: next to
   DNA Calc 0.3.0 the IDE installs, so DNA Calc's installer then takes the place of two installations at once. The install locations have to be
   settled before either of the two goes out, because both use the main folder.

## Where this stands, 1 January 2027

No installer and no update is published before the owner has settled the locations.

On master, in no published version yet: an installer that fails leaves the old version in place, and Restore no longer puts changes
into an empty workbook when a workbook of the same name is open in another window.

On master since the evening of 1 January, as version 0.3.1, in no published version:
- the installer, with a trial on GitHub's Windows machine (`program.yml`, part `one-folder`): small stand-in programs in installers with the
  real folders and identities, made by `tools/release/stand-ins/make.sh`, and `tools/release/Try-OneFolder.ps1`. It passed on 1 January (run 53133582018, and 53186069226 as it went to master), also where the
  installation over the IDE alone fails near its end: the IDE is then as it was;
- its first run showed that Windows Installer refuses an MSI whose table `Upgrade` has the codes of two products in the wrong order, which
  wixl writes and no tool on Linux complains about. `put_upgrades_in_order` in `installer.rs` repairs it. So every change of the MSI is
  tried on Windows before it is published;
- the updater: the new product `dnacalc-windows-x64`, the end of the old one, helpers in `CalcVBA`;
- the program: **New version** in the old folder, CreateObject, Visual Studio's entry, the state of the old installation,
  and the code that finds and starts the IDE and CalcVBA, with the name people see.

Tried on the owner's computer, 1 January, on a hidden desktop and with settings of its own (`tools/release/Try-WithIde.ps1`): this DNA Calc
beside the IDE's first build with the new names. Visual Basic starts `IDE\CalcIDE.exe` by its loader, the IDE shows the workbook's project and modules,
both use `CalcVBA\calcvba-service.exe`, and an edit of a module's file calculates in the sheet. Not tried: what the IDE looks like (the
pictures of a hidden desktop stay white), typing in the IDE, its debugger, and the IDE started on its own.

Next, in this order:
1. The IDE looks in `..\CalcVBA` first when it starts on its own; today DNA Calc tells it where CalcVBA is.
2. A first installer with the real IDE, tried with `program.yml`, part `installer`.
3. The owner settles the install locations. Nothing with this layout is published before.
4. Better behaviour when an installer finds DNA Calc open: close without the question, keep the changes in the journal, and start
   again after the update with the changes offered. Today a person sees the question behind the installer and waits half a minute.
5. The first update from within DNA Calc: the steps are in APP_UPDATES.md, "Before the first use". The owner signs it.
6. Code signing with the owner's certificate, when the release process is settled.
