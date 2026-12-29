# One folder for DNA Calc, its IDE, CalcVBA and CalcDb (dc-iqu0m)

Written 29 December 2026. This is DNA Calc's part of a layout that is agreed with the IDE's project. **Nothing here is built, and no
code changes before the owner has confirmed the layout.** The first public update waits for it too: the updater never deletes a
file, so a folder that goes out under a wrong name stays on people's computers.

**The IDE's name is open** until Friday, 1 January 2027, and with it its file names, its line in the Start menu and in Installed apps, its
registry key, the names for WinGet and its repository. "DNA Calc IDE" and every `DnaCalc.IDE`, `DnaCalc.Loader` and `Software\DNA Calc\IDE`
below are placeholders.

## The layout

```text
%LOCALAPPDATA%\Programs\DnaCalc\
    dna-calc-desktop.exe, XLCALL32.DLL, ...    DNA Calc's own files, at the top
    IDE\        DnaCalc.IDE.exe, DnaCalc.Loader.exe (today DnaKode\DnaKode.IDE.exe, DnaKode.Loader.exe)
    CalcVBA\    calcvba-service.exe, calcvba-cli.exe (today at the top)
    CalcDb\     later
```

There are two installers, DNA Calc's with everything and the IDE's own, and only one of them is ever installed. The Start menu has
"DNA Calc" and "DNA Calc IDE", Installed apps one line of these two, with the publisher DNA Kode. DNA Calc keeps the registry key
`HKCU\Software\DNA Calc\DNA Calc`, whose `InstallDir` says that DNA Calc itself is there. The IDE has `HKCU\Software\DNA Calc\IDE`.

Settings stay where they are (`platform/calc-platform-desktop/src/folders.rs`). `%LOCALAPPDATA%\DnaCalc` is the settings folder and
not the program's, which is below `Programs`.

Not confirmed by the owner on 29 December: that the main folder is the one without a space, and the names for WinGet.

## What changes, by file

### The program

| File | Change |
|---|---|
| `apps/dna-calc-desktop/src/code_editor.rs` | `IDE` and the two new file names. Recognize the IDE by the exact names `DnaCalc.IDE` and `DnaCalc.Loader`, and by the old ones that start with `dnakode`. Not by `dnacalc`: `dnacalc.exe` is the runner. `tools` looks in `CalcVBA` |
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

1. The owner confirms the layout. The IDE's rename is done and tested on its side.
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
| DNA Calc 0.3.0 | the IDE | refused, and points to DNA Calc's new installer |
| DNA Calc, new | DNA Calc 0.3.0 | refused: a newer one is installed |
| the IDE, or 0.3.0 | DNA Calc, made to fail halfway | what was there works as before |
| DNA Calc, the IDE, the service or Excel with our clock open | DNA Calc | what Windows Installer asks; no file of two versions side by side afterwards |
| DNA Calc | uninstall | no program file and no key left; settings there |
| 0.3.0 | the last update at the old address | **New version** leads to the download page; nothing else is fetched |
| DNA Calc, new | an update while the service runs | "Restart now" does not wait for it |
| DNA Calc, new | an update while the IDE is open | asks to close "DNA Calc IDE" |

On Linux, before that: the updater's tests with a program that runs in `CalcVBA`, a list for the old product, and a fork's installer that
does not name `DnaCalc`.

## What the layout does not say yet

1. **Which CalcVBA is in the folder.** DNA Calc has CalcVBA inside, and a debugger of another version may not find a running macro. The IDE
   on its own takes CalcVBA's release archive, with templates and licence. DNA Calc's installer builds the two programs from the
   commit it uses itself. Proposal: DNA Calc goes on so, and adds the archive's other files from the same commit. Both installers then have
   the same list of files, and a repair of DNA Calc does not wait for a release of CalcVBA.
2. **What is in the IDE's key.** Proposal: one value, `InstallDir`, the full path of the folder `IDE`.
3. **The first version** of the new layout, as above, because the IDE's installer has to know it.

## Where this stands, 29 December 2026

Paused until after Friday, 1 January 2027. No installer and no update is published before the layout is confirmed.

Done: an installer that fails leaves the old version in place. Restore no longer puts changes into an empty workbook when a workbook
of the same name is open in another window. This is on master, and in no published version yet.

Next, in this order:
1. The owner confirms the layout, and the IDE's name with its file names, registry key, WinGet names and repository.
2. The change of the installer, the updater and the program to one folder, as above, with the tests on Windows.
3. A first installer with all of it, tried with `program.yml`, part `installer`, before it is published.
4. Better behaviour when an installer finds DNA Calc open: close without the question, keep the changes in the journal, and start
   again after the update with the changes offered. Today a person sees the question behind the installer and waits half a minute.
5. The first update from within DNA Calc: the steps are in APP_UPDATES.md, "Before the first use". The owner signs it.
6. Code signing with the owner's certificate, when the release process is settled.
