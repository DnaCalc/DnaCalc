# Windows compatibility: running what was made for Windows elsewhere

Asked for by the owner on 25 December 2026. This page says what the setting means, where it is kept and which part of the
program does what. For the people who use it: `docs/user/add-ins.md`.

## Two ways to run an add-in or a macro off Windows

| | Windows compatibility off (the default) | on |
|---|---|---|
| Meant for | Add-ins and macros made or built for Linux, Mac or the browser, and simple ones that need nothing of Windows. | Something you have already, made for Windows, that you want to try. |
| What it does | What it says in our guides, and nothing in secret. What isn't there is refused with a reason. | Its best: translates, stands in for parts of Windows, and goes on where it can. |
| From one version to the next | Stable. Build on this. | Changes. Something that ran can stop, and something that failed can start. |

It is like Windows' own "run this program in compatibility mode for Windows XP". The guides call the way without it **portable**.

## It gives no rights

Macro security (Off, Guarded, Unguarded) says what code *may* do. Windows compatibility says how what it asks for is *understood*.
The two are independent. Turning compatibility on never lets code do something that its security level refuses, and a Windows add-in
still needs Unguarded, as any native add-in does.

## Where it is kept

- The setting belongs to one add-in or one workbook, on one computer. The person sets it. A file never asks for it or turns it on by
  itself; DNA Calc may say that a file seems to need it.
- Add-ins in the app: `"windows": true` on the add-in's line in the per-user `addins.json`, with a check box in the Add-ins window.
- For one run: `--windows-compatibility`. It holds for every add-in on the command line and for the workbook's macros.
- On Windows there is no such setting and the option is refused: everything runs as it was built.
- In code it is a `bool` named `windows_compatibility`. In the page's contract it is `AddinSummary::windows_compatibility`: `None` where
  the choice doesn't exist.

## What is under it

| | Off | On |
|---|---|---|
| A Windows Excel-DNA `.xll` | Refused. The message names the setting. | Its .NET parts are taken out and run in our Excel-DNA host. |
| Another Windows `.xll` (C, C++) | Refused. | Refused: it is machine code for Windows. |
| Excel's objects in a .NET add-in, cast to COM interfaces | No | Yes, through a proxy. |
| VBA: `C:\...` paths, `Declare` of Windows functions | To be decided with the VBA work: see below. | Translated and stood in for. |
| VBA: classes that are plain language (`Scripting.Dictionary`, `Collection`) | Yes | Yes |

VBA's part is built by the work on macros off Windows. Until it is connected, macros behave as they did: `dnacalc` always translates paths
through its mounts, the window does not, and both stand in for some Windows functions at Unguarded.

## How a Windows Excel-DNA add-in is loaded

`crates/calc-addin-host/src/windows_addin.rs`:

1. Read the file as data. An Excel-DNA `.xll` carries its assemblies and its `.dna` as resources, some compressed. One that isn't packed
   has them beside it.
2. Leave out Excel-DNA's own three assemblies and take ours, with our native host.
3. Correct the `.dna`: files instead of resources, and any newer .NET instead of only the one it was built for.
4. Write the result to the cache folder, and load it as any add-in built for Linux. The file the person chose is never changed.
5. Say beforehand what in it will not work, from the names it uses: windows of Windows Forms or WPF, the registry, Windows' own libraries.

The add-in's assemblies are not rewritten. Our host's files are in a folder `excel-dna` that comes with DNA Calc
(`migration/linux-addins.sh` makes it). Without that folder the message says so.
What was tried before this was built: `migration/exceldna-linux/as-is/README.md`.
