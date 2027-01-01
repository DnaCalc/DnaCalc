# The Workshop

The Workshop is the page in DNA Calc where you choose what you write macros, scripts and add-ins in. Excel has nothing like it, because
Excel brings its own Visual Basic window. DNA Calc works with the code editor you like.

You may never need it. If DNA Calc IDE, our editor for Windows, came with your DNA Calc, **Alt+F11** opens your macros there at once. Otherwise
the first Alt+F11 opens the Workshop, you choose an editor, and from then on Alt+F11 goes straight to it.

**To open it**, press **Alt+Shift+F11**, or choose **Workshop** on the **Developer** tab, or **File**, **Options**, **Workshop…**. Esc closes it.

## What it does and what it leaves alone

- It lists the editors it finds on your computer. If yours isn't among them, choose **Another program…** and show where it is.
- It remembers one editor for each kind of code, so macros can open in one and Python in another.
- It installs nothing and changes no settings of your editor. It changes a file of a project only when you press the button that says so (see
  [Visual Studio](#visual-studio)). Where something has to be installed, it shows the command, or opens the maker's
  page.
- A workbook or a project can't choose which program starts. Only you can.
- If your editor is no longer there, the Workshop says so. It doesn't take another one by itself.

**Forget this choice** takes a choice back. Your editor and your projects stay as they are.

## What you can write

| Kind of code | What it is for | Where it works |
|---|---|---|
| **VBA** | The macros in the open workbook. See [Edit macros in a code editor](macros.md#edit-macros-in-a-code-editor) | Windows, Linux, Mac |
| **C#, VB.NET, F#** | Add-ins made with [Excel-DNA](https://excel-dna.net), which is free | Windows. For other systems see [Add-ins](add-ins.md#an-xll-add-in-on-linux-on-a-mac-or-in-the-browser) |
| **Python** | Functions and macros with [xlOil](https://xloil.readthedocs.io), which is free, or [PyXLL](https://www.pyxll.com), which is a commercial product | Windows |
| **Java, Scala, Kotlin, Clojure** | Functions and macros with [Jinx](https://exceljava.com), which is a commercial product | Windows |
| **JavaScript** | Office Add-ins | Everywhere |

PyXLL and Jinx are made by another company. You buy them there, not from us, and both have a free trial.

In a browser, the Workshop only explains what works there. A web page can't start a program on your computer.

## Your projects

For every kind except VBA you can add the folders of your projects. A press on a project opens it in your editor. The list keeps the last
twenty. Taking a project off the list doesn't delete anything.

A built add-in loads through the [Add-ins window](add-ins.md#load-an-add-in), which the Workshop links to.

## Visual Studio

Most people who make add-ins with Excel-DNA do it in Microsoft's Visual Studio, on Windows. You can go on exactly as you do for Excel. The
Workshop finds Visual Studio 2022 and 2026, and a project in your list opens there.

**Start a new add-in.** Run `dotnet new install ExcelDna.Templates` once. From then on Visual Studio's **Create a new project** lists
**Excel-DNA Add-In with function**. The template names .NET 6, which Microsoft no longer supports: in the project file, change
`net6.0-windows` to `net10.0-windows`.

**Start DNA Calc with F5.** Press **Add DNA Calc to its Run button** beside your project in the Workshop. In Visual Studio, click the arrow
beside the green Run button and choose **DNA Calc**. From then on F5 builds the add-in, starts DNA Calc with it, and stops at your
breakpoints. Choose **Excel** from the same arrow to go back. This works for .NET and for .NET Framework 4.8.

The button writes one entry into the project's file `Properties\launchSettings.json` (`My Project\launchSettings.json` for VB.NET) and
leaves the rest of the file as it was. Excel-DNA keeps its own entry for Excel there, and leaves DNA Calc's alone. You can also write the
entry yourself, with your project's name for `MyFunctions`:

```json
{
  "profiles": {
    "DNA Calc": {
      "commandName": "Executable",
      "executablePath": "%LOCALAPPDATA%\\Programs\\DNA Calc\\dna-calc-desktop.exe",
      "commandLineArgs": "--app --xll \"$(TargetDir)MyFunctions-AddIn64.xll\"",
      "environmentVariables": { "DNACALC_DEBUGGING": "1" }
    }
  }
}
```

- To start with a workbook, add `--open` and the workbook's path in quotes to `commandLineArgs`.
- `DNACALC_DEBUGGING` tells DNA Calc that a debugger started it, as the option `--debugging` does on a command line. **Stop Debugging** ends
  a program at once, as if it had crashed. With this setting DNA Calc doesn't offer to recover the workbook of that run. So save a workbook
  you want to keep. It also doesn't update itself in such a run.
- An add-in named on the command line loads without a question, whatever your [macro security](macros.md) says, because you named it.
- The add-ins in your own list load too, as in Excel.

**Debug a DNA Calc that already runs.** Load your add-in in the Add-ins window. In Visual Studio choose **Debug**, **Attach to Process…**, and
then `dna-calc-desktop.exe`.

**If a build says that the .xll is in use**, a DNA Calc or an Excel has it loaded. Unload it in the Add-ins window, or close that program.

**A project of the older kind**, for .NET Framework with a `packages.config`, has no `launchSettings.json`. Open the project's properties,
choose **Debug**, **Start external program**, and give the path of `dna-calc-desktop.exe`. As the command line arguments give
`--app --debugging --xll MyFunctions-AddIn64.xll`.

Macros in a workbook don't open in Visual Studio, because it has no VBA.

## Where your choices are kept

In the file `workshop.json`: on Windows in `%LOCALAPPDATA%\DnaCalc`, on Linux in `~/.config/dnacalc`, on a Mac in
`~/Library/Application Support/DNA Calc`. It holds only paths and choices. If you delete it, DNA Calc asks again.
