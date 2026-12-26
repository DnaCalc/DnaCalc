DNA Calc @VERSION@ for Omarchy (x86-64)

DNA Calc for Linux, which follows the theme and the tiles of an Omarchy desktop. An early version.

  dna-calc [book.xlsx]     opens a workbook
  dna-calc --desktop       prints what it found of the desktop: session, tiling, corners, theme

  dnacalc tui [book.xlsx]  the same workbooks in a terminal
  dnacalc --help           reads, changes and recalculates workbooks from a script

Settings are kept in ~/.config/dnacalc and the window's own data in ~/.local/share/dnacalc/webview.

A workbook's VBA macros do not run until you allow them. The setting is called macro security and has
three levels: Off, where no macro runs and where you start; Guarded, where macros can change the
workbook but cannot reach your files or other programs; and Unguarded, where they can do anything
you can. Choose it for each workbook in the bar above the cells. https://dnacalc.com/help/macros/

Add-ins written in VBA (.xlam) and Office Add-ins (a zip, or manifest.xml beside its files) load as
they are: press Alt+Q, type add-ins, press Enter. Each has its own macro security there. An .xll file
and a COM add-in are Windows programs. The source of an .xll add-in can often be built again for
Linux. One that was made with .NET you can also try as it is: choose it, tick Windows compatibility
and press Load. It may work, work in part or not work, and it needs the package dotnet-runtime.
https://dnacalc.com/help/add-ins/

In /usr/share/dna-calc: first-addin, an add-in to try and change, and agent-skill, which tells a
coding agent how to work on workbooks with dnacalc.

DNA Calc is independent software. It is not made, endorsed or supported by Omarchy or its foundation.
The file copyright is the MIT licence of DNA Calc. THIRD-PARTY-NOTICES.txt lists the notices of ported code and
the crates linked in. https://github.com/DnaCalc/DnaCalc/tree/master/deploy/linux/omarchy
