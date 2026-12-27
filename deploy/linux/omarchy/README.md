# DNA Calc for Omarchy

A spreadsheet program for Excel workbooks that belongs on an [Omarchy](https://omarchy.org) desktop. It opens, calculates, edits and
saves `.xlsx`, `.xlsm` and `.xlsb` files itself, without Excel, in a window that takes the colors of your theme and fits its tile.

![A sales plan with a chart in DNA Calc, in the colors of Tokyo Night](pictures/tokyo-night.png)

**This is an early version.** It was tried in an Arch container on a virtual screen, and not yet on a real Omarchy machine. See
[what was tried](#what-was-tried).

## Install

Download `dna-calc-omarchy-bin-0.3.0-1-x86_64.pkg.tar.zst` from the
[release](https://github.com/DnaCalc/DnaCalc/releases/tag/omarchy-v0.3.0), then:

```sh
sudo pacman -U dna-calc-omarchy-bin-0.3.0-1-x86_64.pkg.tar.zst
```

DNA Calc then stands among the apps (Super+Alt+Space), and `dna-calc book.xlsx` opens a workbook from a terminal. To remove it:
`sudo pacman -R dna-calc-omarchy-bin`.

To build the package yourself, put [`PKGBUILD`](https://github.com/DnaCalc/DnaCalc/releases/download/omarchy-v0.3.0/PKGBUILD)
in an empty folder and run `makepkg -si`. It downloads the release's program and checks its checksum.

DNA Calc looks for a newer version when it starts and every few hours, and sends nothing about you or your workbooks. When there is one, a
button **New version** stands at the top. It changes nothing by itself, because pacman looks after the program: install the new package as
above. To stop the looking, choose File, Options, Updates.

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
- **Each workbook has a window of its own**, so a second one gets a tile of its own.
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
Unguarded, where they can do whatever you can, as when you enable macros in Excel. Each workbook and each add-in has its own level. [Macros in DNA Calc](../../../docs/user/macros.md) shows
how to choose.

**Add-ins.** An Excel add-in brings a workbook more functions, buttons or panels. Whether yours loads depends on how it was made:

| Your add-in | On Omarchy | Macro security |
|---|---|---|
| Written in VBA: `.xlam`, `.xla` | Loads as it is. Its functions work, its ribbon buttons do not appear | Guarded, or Unguarded if you choose it for this add-in |
| Office Add-in, the kind from Microsoft's store: a `.zip`, or `manifest.xml` beside its files | Loads as it is, with its functions, panels and ribbon buttons. Its dialogs and signing in do not work | Guarded |
| `.xll`, made in C, C++, C# or Python | [Built again for Linux](../../../docs/architecture/LINUX_ADDINS.md) from its source, it can load. The Windows file does not, except some made with Excel-DNA, see below | Unguarded: it is a program with all your rights, so DNA Calc asks you before it loads it |
| COM add-in | Some made with .NET can be tried, see below. The others need Windows | Unguarded, as above |

To load one, press Alt+Q, type `add-ins`, press Enter and choose Browse. DNA Calc loads it again at the next start. The package has a small
Office Add-in to try and change:

```sh
dna-calc --addin /usr/share/dna-calc/first-addin/manifest.xml --macros guarded
```

Then `=FIRST.GROSS(100)` in a cell gives 115, and the button Prices at the end of the Home tab opens its panel.

![An add-in's panel beside the worksheet](pictures/add-in.png)

**An add-in made for Windows, as it is.** You can try an `.xll` made with Excel-DNA, or a COM add-in made with .NET, without building it
again. This needs .NET (`sudo pacman -S dotnet-runtime`). Choose the add-in in the same window, tick **Windows compatibility** and press
Load. DNA Calc then stands in for some of what Windows would give the add-in. It may work, work in part or not work.
[Windows compatibility](../../../docs/user/add-ins.md#windows-compatibility) says what to expect.

[Add-ins in DNA Calc](../../../docs/user/add-ins.md) helps you find out which kind you have, and
[the guide for Linux](../../../docs/guide/LINUX.md#4-add-ins) shows how to write one.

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

`dnacalc --help` lists the rest. For coding agents the package has a short description of these commands, a skill, in
`/usr/share/dna-calc/agent-skill/dnacalc`. For Claude Code, link it into your home folder:

```sh
mkdir -p ~/.claude/skills && ln -s /usr/share/dna-calc/agent-skill/dnacalc ~/.claude/skills/
```

## Workbooks in Git

Git shows a changed workbook only as "Binary files differ". `dnacalc text` prints a workbook's cells, names and macros as lines of text, and
Git can compare those. Set it up once:

```sh
git config --global diff.dnacalc.textconv "dnacalc text"
echo '*.xls[xmb] diff=dnacalc' >> .gitattributes
```

`git diff`, `git show` and `git log -p` then show which cells changed, with the old and the new content.

## It is DNA Calc for Linux

This is the same DNA Calc as on other desktops. It looks at the desktop it runs on and adapts. Elsewhere it has a title bar and its own
colors. More about [DNA Calc](https://dnacalc.com) and [how it adapts](../../../docs/plan/OMARCHY.md).

## If the window stays empty

On some NVIDIA drivers WebKitGTK, which draws the window, needs this:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 dna-calc
```

## What was tried

Version 0.3.0 was installed with pacman, new and over 0.2.0, in clean Arch containers (WebKitGTK 2.54.6). It was used there under Sway, on
a virtual screen:

- the four themes above, changed while it ran, with a workbook and its chart, and an edit saved to it;
- a second workbook, which opened in a tile of its own;
- the Office Add-in of the package: its functions, its button on the ribbon, and its panel, with the mouse;
- with `dnacalc`: an `.xll` add-in in C, built on Arch, and two Windows `.xll` files made with Excel-DNA, on Arch's .NET 11;
- `dnacalc tui` in the terminal foot in the four themes, and `git diff` of a changed workbook.

The small tile, finding a command, Excel's shortcuts and the print preview were tried so with version 0.1.0.

That Hyprland's corners are followed was tried with a program that answers as Hyprland does.

Not tried yet: a real Omarchy machine, Hyprland itself, a graphics card, a touchpad, more than one screen, a screen scaled to more than
100%, and printing on paper.

## Say what is wrong

[Open an issue](https://github.com/DnaCalc/DnaCalc/issues) with what `dna-calc --desktop` prints.

DNA Calc is free software under the MIT licence, made by DNA Kode. It is independent. It is not made, endorsed or supported by Omarchy or its
foundation. Omarchy is their trademark, used here to say what this package is for.
