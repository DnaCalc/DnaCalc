DNA Calc @VERSION@ for Linux (x86-64)

Opens, calculates, edits and saves Excel workbooks in a window of its own.

Install on Ubuntu 24.04 or later, or Debian 13:

  sudo apt install ./dna-calc_@VERSION@_amd64.deb

It then stands among the applications as DNA Calc. From a terminal:

  dna-calc [book.xlsx]
  dna-calc --desktop       what it found of your desktop
  dna-calc --macros off|guarded|unguarded [--open book.xlsm]
  dna-calc --help

On another distribution, install WebKitGTK 4.1 (Fedora and Arch: webkit2gtk-4.1), unpack
dna-calc-@VERSION@-linux-x64.tar.gz over /usr/local, or run bin/dna-calc from where you unpacked it.

Settings are kept in ~/.config/dnacalc and the window's own data in ~/.local/share/dnacalc/webview.
Macros in a workbook do not run until you allow them. The setting is called macro security and has
three levels: Off, where no macro runs and where you start; Guarded, where macros can work on the
workbook but cannot reach your files or other programs; and Unguarded, where they can do anything
you can. Choose it for each workbook in the bar above the cells. https://dnacalc.com/help/macros/

Add-ins written in VBA (.xlam) and Office Add-ins (a zip, or manifest.xml beside its files) load as
they are: press Alt+Q, type add-ins, press Enter. Each has its own macro security there. An .xll file or a COM add-in is a Windows program
and does not load here, but the source of an .xll add-in can often be built again for Linux.
https://dnacalc.com/help/add-ins/

A first add-in to try and change is in share/dna-calc/first-addin. The guide goes from here to an
add-in of your own, with what works and what does not:
https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/LINUX.md

LICENSE is the MIT licence of DNA Calc. THIRD-PARTY-NOTICES.txt lists the notices of ported code and
the crates linked in. https://dnacalc.com
