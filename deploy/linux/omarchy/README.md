# DNA Calc for Omarchy

A spreadsheet for Excel workbooks that belongs on an [Omarchy](https://omarchy.org) desktop. It opens, calculates, edits and saves
`.xlsx`, `.xlsm` and `.xlsb` files with its own engine, in a window that takes your theme and fits your tiles.

![A sales model in DNA Calc, and beside it the same workbook in the terminal, in the colors of Tokyo Night](pictures/tokyo-night.png)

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

The window, the ribbon, the grid, the panels and the dialogs have the colors of the theme you use. Change the theme and DNA Calc
changes with it, while it runs. All 24 themes that Omarchy ships are held to one rule: text stays readable. Where a theme's color would
not read on its ground, DNA Calc uses the nearest shade that does. Filled cells keep the colors of the workbook, and black text on a
dark worksheet takes the color of the theme's text. The file does not change.

| Gruvbox | Catppuccin Latte | Rosé Pine |
|---|---|---|
| ![Gruvbox](pictures/gruvbox.png) | ![Catppuccin Latte](pictures/catppuccin-latte.png) | ![Rosé Pine](pictures/rose-pine.png) |

Customize, "Use the desktop's colors" turns it off.

## It fits a tile

- There is no title bar. The corners are the ones that Hyprland has.
- In a narrow or low tile DNA Calc shows the cells and the formula bar, and nothing else. **Ctrl+Shift+F1** switches between that and the
  full window at any size.
- **Alt+Q** finds any command, cell or name. Type, move with the arrow keys, Enter.
- Every ribbon command has Excel's key tips. In the small form Alt brings the ribbon back for as long as you use them.
- Excel's shortcuts work, and Super stays Omarchy's. Super+C, Super+V and Super+X copy, paste and cut.

`dna-calc --desktop` prints what the program found of your desktop.

## It also runs in the terminal

`dnacalc tui book.xlsx` opens a workbook in the terminal you are in, in its own 16 colors, with Excel's keys. `/` lists every command. It
is the first version: it shows no charts and runs no macros. For scripts and agents, `dnacalc get`, `set` and
`recalc` read, change and recalculate workbooks without a window, with `--json` for programs. `diff` recalculates a workbook and names
the cells where the result is not the value saved in the file.

```sh
dnacalc set plan.xlsx B2 "=SUM(B5:B9)" --out new.xlsx
dnacalc get new.xlsx B2 --json
```

## It is DNA Calc for Linux

There is one program with a window. It looks at the desktop it runs on and adapts, so the same program on another desktop has a title bar and DNA
Calc's own colors. More about [DNA Calc](https://dnacalc.com) and [how this works](../../../docs/plan/OMARCHY.md).

VBA macros start off; choose their level under Macros. Excel add-ins made for Windows do not load on Linux.

## If the window stays empty

On some NVIDIA drivers WebKitGTK, which draws the window, needs this:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 dna-calc
```

## What was tried

Version 0.1.0 was installed with pacman in a clean Arch container (WebKitGTK 2.54.6) and used there under Sway, on a virtual screen:

- the four themes above and Nord, changed while it ran, with a real workbook, its chart and the print preview;
- a workbook written by a script (openpyxl), which calculates as it opens, and an edit saved to it;
- the small form, the command finder, the shortcuts, and `dnacalc tui` in the terminal foot.

That Hyprland's corners are followed was tried with a program that answers as Hyprland does.

Not tried yet: a real Omarchy machine, Hyprland itself, a graphics card, the mouse or a touchpad, more than one screen, a screen scaled to
more than 100%, and printing on paper.

## Say what is wrong

[Open an issue](https://github.com/DnaCalc/DnaCalc/issues) with what `dna-calc --desktop` prints.

DNA Calc is free software under the MIT licence, made by DNA Kode. It is independent. It is not made, endorsed or supported by Omarchy or its
foundation. Omarchy is their trademark, used here to say what this package is for.
