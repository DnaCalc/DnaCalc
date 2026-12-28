# The Workshop

The Workshop is the page in DNA Calc where you choose what you write macros, scripts and add-ins in. Excel has nothing like it, because
Excel brings its own Visual Basic window. DNA Calc works with the code editor you like.

You may never need it. If DNA Kode, our editor for Windows, came with your DNA Calc, **Alt+F11** opens your macros there at once. Otherwise
the first Alt+F11 opens the Workshop, you choose an editor, and from then on Alt+F11 goes straight to it.

**To open it**, press **Alt+Shift+F11**, or choose **Workshop** on the **Developer** tab, or **File**, **Options**, **Workshop…**. Esc closes it.

## What it does and what it leaves alone

- It lists the editors it finds on your computer. If yours isn't among them, choose **Another program…** and show where it is.
- It remembers one editor for each kind of code, so macros can open in one and Python in another.
- It installs nothing and changes no settings of your editor. Where something has to be installed, it shows the command, or opens the maker's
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

## Where your choices are kept

In the file `workshop.json`: on Windows in `%LOCALAPPDATA%\DnaCalc`, on Linux in `~/.config/dnacalc`, on a Mac in
`~/Library/Application Support/DNA Calc`. It holds only paths and choices. If you delete it, DNA Calc asks again.
