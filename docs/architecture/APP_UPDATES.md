# How an installed DNA Calc updates itself

Written 26 December 2026 (dc-iqu0m). It answers question 6 of [INSTALLATION.md](../plan/INSTALLATION.md): the owner wants
fixes to reach people fast, through a small updater of our own. The code is `platform/calc-update` (files, patches,
signatures), `apps/dna-calc-desktop/src/app/update.rs` (the running program), `apps/dna-shell/src/workbook/update.rs` (what
the person sees) and `tools/xtask-harness/src/package/update.rs` (what a release publishes).

It is switched on by the public keys in `apps/dna-calc-desktop/update-keys.txt`. What is left before the first use is
in the last section.

## What the person meets

1. DNA Calc looks for a newer version a few seconds after it starts and every three hours. The request carries nothing about the
   person, the computer or the workbook. It fetches and prepares a newer version while the person works.
2. When it is prepared, a button **Update ready** stands in the title bar. Nothing else moves. The button opens a line above the
   sheet with what is new and three choices: **Restart now**, **When I close DNA Calc**, **Later**.
3. *Restart now* closes every open DNA Calc, with the usual questions about changed workbooks, and opens the new one with the
   same files. Cancel in any of those questions calls the update off for all, and what had closed opens again.
4. File, Options, **Updates…** says which version this is, looks at once, and switches looking off. `DNACALC_UPDATES=off` in the
   environment switches it off for a whole computer.
5. Where DNA Calc may not write to its own folder (the `.deb`, a company's installation) the button says **New version**
   and leads to the download page.

Nothing is installed without the person's click.

## What the site has

One folder for each product, `https://dnacalc.com/updates/dnacalc-windows-x64/`:

| File | What |
|---|---|
| `release.json` | The version, its build number (the count of commits), what is new, and for every file its size and SHA-256, the packed whole file, and the patches with the SHA-256 of the old file each is for |
| `release.json.minisig` | The owner's signature on that list |
| `<name>.<sha>.br` | A whole file, packed with Brotli |
| `<name>.<old sha>-<new sha>.patch` | What makes the new file of an old one |

A DNA Calc built before 28 December 2026 takes at most 100 files. A release with more puts the others in `more`, a second part of the list. Such a
program passes over it and becomes the new DNA Calc without those files. That one finds that files of its own build are not there,
and offers them as an update of their own. The files beside the
program are in the first part, and a folder never comes in part. Names have only letters, digits and `. _ -`, so no folder of the program can have a space.

The names of the last two say what is in them, so they never change once they are there. The list and its signature change
with each release, the list last. A program that reads the old one of the two and the new other finds that they do not
belong together, and looks again later.

## Binary patches

A patch works as bsdiff's do: stretches of the old file plus small differences, and the bytes that are only in the new one. We
make it with a table of hashes instead of a suffix array, which needs about an eighth of the time. Measured on
the two published Linux programs, 0.1.0 and 0.2.0, a full day of many commits apart (214 and 218 MB):

| | Bytes to fetch | Time to make | Time to apply |
|---|---|---|---|
| The whole file, zstd 19 | 47.3 MB | | |
| The whole file, Brotli 9 (what we send) | 49.5 MB | 94 s | 1 s |
| zstd with the old file as its dictionary, level 22 | 15.9 MB | 330 s | 0.4 s |
| bsdiff with bzip2 | 14.4 MB | 209 s | |
| **Ours, with Brotli 9** | **14.8 MB** | **26 s** | **0.5 s** |

The patched file is the released file byte for byte. This matters for the virus scanner and for Windows' own checks: the
publisher's signature on the program stays whole, and its reputation comes along, because nothing is assembled that was not
signed. A changed file for which no patch fits, or whose patch does not serve, comes whole. A file that did not change is not
fetched.

## Why a person can trust what arrives

| Threat | What stops it |
|---|---|
| Somebody changes files on the site, or on the way | Every file must have the SHA-256 of the list, and the list must have the owner's signature. HTTPS alone is not relied on. |
| Somebody controls the site and writes a list of their own | They do not have the key. It never is on the site's host, in the repository or with an agent. In 2025 Notepad++'s updater was misused this way: its list was not signed. |
| An old release with a known fault is offered again | A program takes only a higher build number than its own. |
| The list of another product is offered | The product's name is in the signed list. |
| A name in the list leads out of the program's folder | Names are plain, at most in folders below the program's. |
| The key is lost or known to others | The program accepts two keys. The second is a spare that is kept apart; the next release then carries new ones. |
| A prepared update is changed on disk before it is used | Its files are compared with the list again when they are used. |

**What it does not stop.** Whoever can write to the person's own folders can already replace DNA Calc; every program installed
without an administrator has this limit. Whoever controls the site can also withhold an update, and the program does not
notice. A short validity of the list would show it, and would need a signature every few days.

The key is an Ed25519 key of [minisign](https://jedisct1.github.io/minisign/), version 2 of which makes one with `-E`. It is not the certificate that
signs the Windows programs, and does not replace it: Windows does not know our key, and only the certificate builds up a
publisher's reputation. Checking on Windows that a new program also has our publisher's certificate is a second lock to add
once signed builds exist.

## Exchanging files that are in use

Windows does not let go of a program that runs, and several DNA Calcs can run from one folder. So:

- Every program that runs from the installation holds a lock on a file of its own, from before its window shows. The system
  releases it however the program ends. A program that another one started over COM does so too, and is never asked to close.
- The new version is prepared whole in `%LOCALAPPDATA%\DNA Calc\updates`, one folder for each installation, and only then has the
  name under which it counts.
- The **new** program finishes the update, started from there. That it runs at all is the first proof that it can.
- It waits until nobody runs from the installation. A DNA Calc that is started just then leaves the name of its file
  and ends; the new one opens it.
- Then it asks the system itself whether the program still runs from there, as another person of the same computer may have it open,
  which no lock shows. Windows cannot be left to refuse: Windows Server 2025 exchanges a program that runs.
- It puts the new files beside the old ones, checks them, and keeps the old ones under a second name. Then it exchanges one file
  after the other, each in one step of the file system, the program itself last. At every moment there is a whole program to start.
- An editor that came with DNA Calc, in a folder of its own (`IDE`), may be open. **Restart now** then asks the person to close it, if the
  release changes a file of that folder; *When I close DNA Calc* waits for a time when it is closed too.
- A helper beside the program or in `CalcVBA`, such as `calcvba-service.exe`, runs on for up to 15 minutes after its last use. Windows lets a program that runs
  be renamed: it goes on as `.old`, the new file takes its name, and a later start removes the old one.
- A file that is in use, by a virus scanner for example, is tried again for 20 seconds. If it stays in use, everything goes back
  and the person reads which file it was.
- What it is about to do stands in a journal. If the computer goes off in the middle, the next start sees which program is there and
  completes the exchange or takes it back.
- It starts the new program and waits until its window has its workbook. If the program ends before that, the old files come back,
  the old program opens the same workbooks, and that build is not offered again.

An update never changes the path of the program, so shortcuts, "Open with" and the COM registration stay right.

DNA Calc moved once, with its installer, from `Programs\DNA Calc` to `Programs\DnaCalc` ([ONE_FOLDER.md](../plan/ONE_FOLDER.md)). The product was
`dna-calc-windows-x64` before. A program of today finishes an update of that name, and in the old folder it looks for none: its
**New version** leads to the installer.

## Signatures: which one says what

There are two, made by the owner at different moments, and neither replaces the other.

| | The programs' signature (Authenticode) | The list's signature (minisign) |
|---|---|---|
| Made with | the owner's code signing certificate, `tools/release/sign.ps1` | `dnacalc-update.key` |
| Read by | Windows, SmartScreen, virus scanners, a company's rules | an installed DNA Calc, before it takes an update |
| Without it | Windows warns about the installer, and a scanner is more suspicious of new files | no installed DNA Calc updates itself |

An update needs only the second. Version 0.3.0 goes out without the first (Govert, 26 December 2026); the certificate comes with
a more careful release process. Then the order is what matters, because a program's signature changes its file:

1. Package the release (`cargo xtask package onecalc`).
2. The owner signs `dna-calc-desktop.exe` and `XLCALL32.DLL` (`sign.ps1 -Phase Payload`).
3. From these signed files, and from nothing older: the MSI, **and** the update (`cargo xtask package update`). A person who
   installs and a person who updates then have the same files, byte for byte, and the next patch fits both.
4. The owner signs the MSI (`sign.ps1 -Phase Msi`) and the update's list (`minisign`).
5. `update-check`, then publish.

Whatever was published is what `--old` names: for 0.3.0 the folder with unsigned files that went into its MSI, for later ones the
signed folder. A program signed again is another file and fits no patch, so each release's folder is kept as it was published. The
step from an unsigned to a signed program needs nothing special: the signature is a part of the patch.

## Making and publishing a release's updates

```text
# 1. As ever: the packages of the release's commit, from a clone with the whole history (the build number counts commits).
cargo xtask package onecalc --out <package>
# 2. Once there is a certificate, the owner signs the programs here (INSTALLATION.md, section 7), before the MSI and the update.
# 3. The update, against the folders of the releases that people have. Keep each release's folder for this.
cargo xtask package update --product dnacalc-windows-x64 --new <package>/DNA-Calc --old <0.2.0 folder> --note "What is new" --out <updates>
# 4. The owner signs the list. It asks for the key's password.
minisign -S -s dnacalc-update.key -m <updates>/release.json
# 5. Each earlier release is updated in a folder of its own, by the code the program uses, and compared with the list.
cargo xtask package update-check --product dnacalc-windows-x64 --out <updates> --old <0.2.0 folder>
# 6. The files go to the site, release.json last.
```

For Linux the product is `dna-calc-linux-x64` and the folders are the unpacked tarballs of `package-desktop.sh`. The Omarchy
package of the same version goes out before that list or with it: it holds the same program in a folder that DNA Calc may not
write to, so its people are told of the new version and have to find the package.

A bad release is not taken back: the next one, with a higher build number, repairs it. To stop one that is only just out, put the
list and signature of the release before it back; those who do not have the bad one yet stay where they are.

**Fast fixes.** From a repair on master to a person's *Update ready* the machine's part is the build and the checks, some
26 seconds per patch, and the upload. The owner's part is the list's signature, and the programs' and the MSI's once there is a certificate.

## A trial on Windows

`tools/release/update-trial.sh <calc-page.block> <kit>` builds, on Linux, two versions for people's Windows with a throwaway key
and a site on the computer itself. On the Windows computer `Try-Update.ps1` in the kit does the rest, in a folder of its own under
`%TEMP%`, with its own settings and page data; an installed DNA Calc is not touched.

| Step | What has to happen |
|---|---|
| `Try-Update.ps1 Start`, change a cell in Two | "Update ready" in both title bars after about half a minute; the log of `Status` shows the patch of the program, not the whole |
| Restart now, then Cancel at the question about saving | nothing is installed (`Status`: old), One is open again |
| Restart now, then Don't Save | both workbooks open again; `Status`: new for all files, and no `.old` or `.new` stays after a minute |
| `Stop`, `Start`, "When I close DNA Calc", close One, then Two | nothing while Two is open; then `Status`: new |
| `Stop`, `Start`, `Damage` at once | no button; "Look now" says that what was offered is not signed; `Status`: old |
| At each step | what the virus scanner says, and how long the exchange takes |

GitHub's Windows machine does the same with `tools/release/Try-RunningUpdate.ps1`, which presses the buttons itself: part `own-update`
of the workflow `program` ([every system](../maintenance/EVERY_SYSTEM.md)).

## How it was tried

- `cargo test -p calc-update`: damaged and foreign lists, signatures and patches, names that lead elsewhere, files in use, an
  exchange cut off after each step, several programs, a new program that does not start. The same tests ran as a
  Windows program under Wine on 26 December 2026, with one more, where Windows' rule for a running program is what stops the
  exchange.
- The whole way in the real program on Linux (development builds with a trial key and a local server, 25 Dec 2026), with
  two DNA Calcs open and one of them with changes: "Restart now", Cancel at the question about saving (nothing was
  installed and the closed one came back), "Restart now" again with Don't Save (installed within two seconds, both
  workbooks opened again), "When I close DNA Calc" (it waited for the last window), and a list changed after signing (it
  was refused, and nothing was offered).
- The whole way on Windows Server 2025, 1 January 2027 (`program.yml`, part `own-update`; `tools/release/Try-RunningUpdate.ps1`):
  two DNA Calcs on a machine at GitHub, one with changes. The update of the program took 7,010 bytes of 310 million, "Restart
  now" with Cancel and with Don't Save, "When I close DNA Calc" and the changed list did as they should, and no file of
  the exchange stayed after the next start.
- The whole way on Windows, 26 December 2026, with the kit of "A trial on Windows" (0.3.0, two DNA Calcs, WebView2, Windows
  Defender on, an unsigned program): every step passed. After Don't Save the workbooks were open again in 7.5 and 9.5 seconds;
  installed on closing, the new program was in place in 4.2 seconds. Not covered: signed files, a patch between versions that
  differ much, and an installation that the MSI made.

## Before the first use

1. Done on 26 December 2026: the owner made the two keys, and the public halves are in the program (`deploy/OWNER_STEPS.md`,
   section 4a).
2. Done on 27 December 2026: the folder `/updates/` is on dnacalc.com, with the owner's yes. The receiver of site releases does
   not touch it.
3. Done on 26 December 2026: one round on a Windows computer.
4. The first public release for Windows has to have the updater inside. A DNA Calc without it (Linux 0.1.0 and 0.2.0) is
   installed anew once.
5. The folder for DNA Calc, its IDE, CalcVBA and CalcDb is final. No update is published before that, because the updater never deletes a
   file: [ONE_FOLDER.md](../plan/ONE_FOLDER.md).

Not covered: DNA Calc - Formula Explorer. Its folder has a second copy of DNA Calc, which would stay old. One installer for both
(INSTALLATION.md, question 1) settles this; the updater then takes that folder as it is.

## Sources

- Microsoft: [code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and
  [SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation): sign every
  release with the same identity, and do not change signed files.
- Notepad++'s updater, CVE-2025-15556: both the list and the files have to be signed.
- [The Update Framework](https://theupdateframework.io/): old releases offered again, and keys that are lost.
- Chromium puts `new_chrome.exe` beside the running program and exchanges it when it is free. Visual Studio Code's
  reports of failed updates name programs that still run and computers that restart in the middle.
