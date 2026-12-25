# DNA Calc for Omarchy

A spreadsheet program for Excel workbooks that belongs on an [Omarchy](https://omarchy.org) desktop. It opens, calculates, edits and
saves `.xlsx`, `.xlsm` and `.xlsb` files itself, without Excel, in a window that takes the colors of your theme and fits its tile.

![A sales plan with a chart in DNA Calc, in the colors of Tokyo Night](pictures/tokyo-night.png)

**This is an early version.** It was tried in an Arch container on a virtual screen, and not yet on a real Omarchy machine. See
[what was tried](#what-was-tried).

## Install

Download `dna-calc-omarchy-bin-0.1.0-1-x86_64.pkg.tar.zst` from the
[release](https://github.com/DnaCalc/DnaCalc/releases/tag/omarchy-v0.1.0), then:

```sh
sudo pacman -U dna-calc-omarchy-bin-0.1.0-1-x86_64.pkg.tar.zst
```

DNA Calc then stands among the apps (Super+Alt+Space), and `dna-calc book.xlsx` opens a workbook from a terminal. To remove it:
`sudo pacman -R dna-calc-omarchy-bin`.

To build the package yourself, put [`PKGBUILD`](https://github.com/DnaCalc/DnaCalc/releases/download/omarchy-v0.1.0/PKGBUILD)
in an empty folder and run `makepkg -si`. It downloads the release's program and checks its checksum.

## It takes your theme

The window, the worksheet and the dialogs have the colors of the theme you use. Change the theme, and DNA Calc changes with it while it
runs.

| Gruvbox | Catppuccin Latte | Rosé Pine |
|---|---|---|
| ![Gruvbox](pictures/gruvbox.png) | ![Catppuccin Latte](pictures/catppuccin-latte.png) | ![Rosé Pine](pictures/rose-pine.png) |

Your workbooks do not change. Cells with a fill color keep it. Black text on a dark worksheet is shown in the theme's text color, and is
still black in the file and on paper. Where two colors of a theme are too close to read, DNA Calc uses a nearby shade; all 24 themes that
come with Omarchy were checked for this.

To have DNA Calc's own colors instead, open the menu at the top right of the window (it shows the name of the view, Grid), then Customize,
and turn off "Use the desktop's colors".

## It fits a tile

![The same workbook in a small tile: only the cells, the formula bar and the sheet tabs](pictures/small-form.png)

- **In a small tile** the menus and toolbars step aside, and the cells, the formula bar and the sheet tabs stay. Ctrl+Shift+F1 switches
  between this and the full window at any size.
- **To find a command** press Alt+Q and type a part of its name, such as "sort". The arrow keys and Enter choose one. A cell address or a
  name in the workbook goes there.
- **Excel's shortcuts work**, and so does Alt, which shows a letter on each menu and button to press next. In a small tile Alt brings the
  menus back for as long as you use them.
- **Super stays Omarchy's.** Super+C, Super+V and Super+X copy, paste and cut.
- There is no title bar, and the window's corners are the ones that Hyprland has.

`dna-calc --desktop` prints what the program found of your desktop.

## Macros and add-ins

**Macros.** A workbook's VBA macros do not run until you allow them. The setting is called macro security and has three levels: Off, where
nothing runs, which is how DNA Calc starts; Guarded, where macros can work on the workbook but not reach your files or other programs; and
Unguarded, where they can do whatever you can, as when you enable macros in Excel. [Macros in DNA Calc](../../../docs/user/macros.md) shows
how to choose.

**Add-ins.** Excel add-ins written in VBA (`.xlam`) load as they are, at every level of macro security: choosing the add-in is the
permission. They run as at Guarded, or as at Unguarded if you chose that level. An add-in that is a Windows program (`.xll` or COM) does
not load. The worksheet functions of an `.xll` add-in can often be built again for Linux from its source; that includes add-ins made with
Excel-DNA, with a version of it that is still in development. In this version, Office Add-ins (the kind from Microsoft's store) do not
load. [Add-ins in DNA Calc](../../../docs/user/add-ins.md) says which kinds load where.

## It also runs in a terminal

`dnacalc tui book.xlsx` opens a workbook in the terminal you are in, with the terminal's own colors and Excel's keys. Press `/` for a list
of all commands and F1 for the keys. This is its first version: it shows no charts and runs no macros.

| | |
|---|---|
| ![In the terminal, Tokyo Night](pictures/terminal-tokyo-night.png) | ![In the terminal, Gruvbox](pictures/terminal-gruvbox.png) |
| ![In the terminal, Catppuccin Latte](pictures/terminal-catppuccin-latte.png) | ![In the terminal, Rosé Pine](pictures/terminal-rose-pine.png) |

The same program works on a workbook without showing it, for scripts and coding agents. This puts a formula in a cell, calculates, saves a
new file and reads the result:

```sh
dnacalc set plan.xlsx B2 "=SUM(B5:B9)" --out new.xlsx
dnacalc get new.xlsx B2 --json
```

`dnacalc --help` lists the rest.

## It is DNA Calc for Linux

This is the same DNA Calc as on other desktops. It looks at the desktop it runs on and adapts. Elsewhere it has a title bar and its own
colors. More about [DNA Calc](https://dnacalc.com) and [how it adapts](../../../docs/plan/OMARCHY.md).

## If the window stays empty

On some NVIDIA drivers WebKitGTK, which draws the window, needs this:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 dna-calc
```

## What was tried

Version 0.1.0 was installed from this release with pacman, and built with `makepkg`, in clean Arch containers (WebKitGTK 2.54.6). It was
used there under Sway, on a virtual screen:

- the four themes above and Nord, changed while it ran, with a workbook, its chart and the print preview;
- a workbook written by a script (openpyxl), which calculates as it opens, and an edit saved to it;
- the small tile, finding a command, the shortcuts, and `dnacalc tui` in the terminal foot.

That Hyprland's corners are followed was tried with a program that answers as Hyprland does.

Not tried yet: a real Omarchy machine, Hyprland itself, a graphics card, the mouse or a touchpad, more than one screen, a screen scaled to
more than 100%, printing on paper, and add-ins in this version's window.

## Say what is wrong

[Open an issue](https://github.com/DnaCalc/DnaCalc/issues) with what `dna-calc --desktop` prints.

DNA Calc is free software under the MIT licence, made by DNA Kode. It is independent. It is not made, endorsed or supported by Omarchy or its
foundation. Omarchy is their trademark, used here to say what this package is for.
