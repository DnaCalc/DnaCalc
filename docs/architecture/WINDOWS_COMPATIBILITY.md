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
| A .NET COM add-in (`.dll`) | Refused. The message names the setting. | An add-in of ours starts its class and calls it as Excel does. |
| Another Windows `.xll` (C, C++) | Refused. | Refused: it is machine code for Windows. |
| Excel's objects in a .NET add-in, cast to COM interfaces | No | Yes, through classes made while it runs. |
| VBA: paths | The computer's own: `/home/ann/book.xlsm`, separator `/`. | `C:\...` for the home folder, `Z:\` for the rest, separator `\`. |
| VBA: `Declare` of a Windows function | Error 53. The message names the setting. | About 60 have a stand-in. The others give an error. |
| VBA: `Declare` of a library built for Linux or Mac | Yes, at Unguarded | Yes, at Unguarded |
| VBA: classes that are plain language (`Scripting.Dictionary`, `Collection`) | Yes | Yes |

## Macros

- **Whose choice.** A workbook's is a check box in the app's Macro security window, kept in `workbooks.json` in the settings folder, with the workbook's macro security
  (`apps/dna-calc-desktop/src/compatibility.rs`). It is `Operation::SetWindowsCompatibility` and `FileMacros::windows_compatibility` in the
  page's contract, and choosing starts the workbook's macros again. A VBA add-in's choice is the add-in's, as for an `.xll`.
- **Files.** `crates/calc-host-vba/src/macro_files.rs` makes one plan for a workbook or add-in: which folders its code reaches, and what
  they are called. The app and `dnacalc` both use it. `dnacalc --mounts FILE` names the folders itself, and that turns Windows paths on too.
- **At Guarded** code reaches no files either way, except folders given with `--mounts`.
- **Windows' own functions.** `crates/calc-vba/src/runtime/portable_declare.rs` refuses them in the portable way, so that code written
  there meets nothing that only looks like Windows. The stand-ins behind the setting are CalcVBA's.
- **Not yet.** `dnacalc serve` gives VBA add-ins no files, so the option changes nothing for them. In the browser there is no choice.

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

## How a .NET COM add-in is loaded

On Windows the registry says which class of which file Excel starts. Here the person chooses the file, and no registry is written.

1. The file has to be a .NET library that names `IDTExtensibility2`. It stays in its folder, with its settings and libraries.
2. Our own small Excel-DNA add-in (`crates/calc-addin-host/dotnet/ComAddIn.cs`) is packed with our host and told where the file is. It
   finds the public classes that implement `IDTExtensibility2`, by the interface's GUID, and starts them.
3. It calls them in Excel's order: `OnConnection`, `GetCustomUI`, the ribbon's `onLoad`, `CTPFactoryAvailable`, `OnStartupComplete`, and at the end
   `OnBeginShutdown` and `OnDisconnection`, while there is still a workbook. Of several ribbons in one file, the first is shown.
4. Excel's objects get the add-in's own interfaces (`crates/calc-object-model/dotnet/ComFace.cs`), known by GUID. So it doesn't matter
   whether the compiler embedded them, the add-in brings the libraries, or it counts on Office to have them. For the last case there are
   stand-ins, made from our own description of the object model (`tools/xtask-harness/src/interop_library.rs`). They are not Microsoft's.
5. `InvokeMember` and `dynamic` work as with COM: any number of arguments, and numbers for enumerations.
6. `Application.Run` runs a macro of an open workbook or a VBA add-in, at that file's own macro security. The control of a ribbon callback can
   be passed on to it. A macro that asks the person something fails there, because the add-in's command can't wait.
7. `System.Configuration` and what log4net and settings classes need from it come from three of Microsoft's packages in the `excel-dna` folder.

Task panes (`crates/calc-addin-host/dotnet/TaskPanes.cs`):

- `CreateCTP` makes the class of the add-in that has this ProgID, GUID or full name. Title, `Visible`, `ContentControl`, `Window`, `Delete` and
  `VisibleStateChange` work, also when the person closes the pane.
- In Excel the content is an ActiveX control, usually a `UserControl` of Windows Forms. Here it has to be a control of `DnaCalc.Forms`, which
  needs a recompile: see [ADDIN_PANES.md](ADDIN_PANES.md). `CreateCTP` of anything else fails and says so, and the add-in goes on without
  its pane when it asked at its start.
- `DockPosition`, `Width` and `Height` are Excel's: in pixels, with its first sizes and its least width, and the add-in hears what the person
  changes. The side that follows the window (the height at the left or right, the width at the top or bottom) reads 0, where Excel gives
  its length.
- Not known: at what place in the order Excel calls `CTPFactoryAvailable`. Microsoft doesn't say. We call it last before `OnStartupComplete`.

What isn't there:

- `Marshal.ReleaseComObject` fails, by the owner's choice. It is one of the reasons why NetOffice add-ins don't run: see below.
- `System.Windows.Forms` has message boxes and nothing else. A library of that name beside the add-in comes first.
- WPF, the registry, `CreateObject` of the add-in's own class.
- An add-in that fails to start is still listed as loaded. A message says why, and the whole error is in the error output.

`migration/exceldna-linux/com-addin` is the example that the tests run, compiled in three ways. `pane-com-addin` beside it has a task pane.

## NetOffice and VSTO: on Windows only, until someone asks

Decided by the owner on 25 December 2026. Add-ins made with NetOffice or with Visual Studio's Office tools (VSTO) run in DNA Calc on
Windows. We don't try to run them unmodified elsewhere. What it would take is written here for whoever asks. Don't start on it without a
person who needs it, and ask the owner first.

**NetOffice** puts classes of its own in front of Excel's objects.

- It takes only real COM objects. On Windows ours are. Off Windows they are plain .NET objects, and it refuses the first one it gets.
- Three small things would get it further: our objects derive from `MarshalByRefObject`, name their class through `ICustomTypeDescriptor`, and
  answer with type information by GUID. NetOffice looks at each of these.
- The fourth is the obstacle. NetOffice calls `Marshal.ReleaseComObject` on every object it gives up, and .NET throws there for anything that isn't a
  COM object, always off Windows. Changing that means changing the add-in's code, or .NET's own library, when it is loaded. The owner's
  view of 25 December is not to interfere, and to leave such an add-in to be rebuilt or patched outside DNA Calc.
- NetOffice is open source (MIT), so the better way is a build of NetOffice itself that leaves out the release where there is no COM. The add-in would
  then need that build beside it and no other change. Nobody has tried it.
- Its task panes and dialogs are Windows Forms: see [PORTING_FORMS.md](PORTING_FORMS.md).

**VSTO** add-ins are started by Microsoft's runtime, which is not open source and is part of Windows' Office world.

- The part that starts them (`VSTOLoader.dll`) is machine code for Windows, so DNA Calc would have to do its work: read the `.vsto` and
  application manifests, check them, load the add-in's assembly and make its `ThisAddIn`.
- The add-in is compiled against `Microsoft.Office.Tools.*`. For .NET Framework 4 and later these are mostly interfaces, and Microsoft's own assemblies
  implement them. Off Windows we would write that implementation: `Factory`, `AddIn`, `CustomTaskPaneCollection`, ribbons made with the
  designer (`RibbonBase` and its controls), and the host items for sheets and lists.
- The runtime's licence lets a person use it on their own devices. It doesn't let us pass it on, take it apart or work around its limits, so none
  of it can be in DNA Calc or patched by it.
- Customizations that belong to one workbook are named in the workbook's custom properties `_AssemblyName` and `_AssemblyLocation`. DNA Calc
  doesn't start these on Windows either.
- What helps today: many VSTO add-ins are thin. Their code against Excel's own objects can move to a plain COM add-in or an Excel-DNA
  add-in, and that runs here.

How the two run on Windows, and how they are tested, is in [the COM host's README](../../crates/calc-com-host/README.md#add-ins-made-with-netoffice-and-vsto).
