# DNA Calc for Omarchy (dc-oknmw)

Spec, 2026-12-24. The owner asked for it on that day: "this is just DNA Calc for Linux being distro- and host-aware",
published as a separate build.

[Omarchy](https://omarchy.org) is a Linux distribution on Arch with the Hyprland window manager, one theme for the whole
desktop and the keyboard first. Facts below were read in [basecamp/omarchy](https://github.com/basecamp/omarchy), version 4
(branch `quattro`), and tried where the last section says so.

## One program

DNA Calc for Omarchy is DNA Calc for Linux. There is no fork and no build switch: the program looks at the desktop it runs on
and adapts while it runs. The same executable on GNOME shows DNA Calc's own colors and a title bar. The Omarchy package differs
in its name, its packaging and its presentation page.

`dna-calc --desktop` prints what the program found: the session, the desktop, whether it tiles, the corners and the theme.

## What adapts

| What | How | Where |
|---|---|---|
| Colors | The theme in use, `~/.local/state/omarchy/current/theme/colors.toml` (version 3: `~/.config/omarchy/current/theme`). A change shows within a moment, without a restart. | `apps/dna-calc-desktop/src/desktop_look.rs`, `app/host_desktop.rs` |
| Corners | Hyprland's `decoration:rounding`, read again when Hyprland reads its settings again | `platform/calc-platform-desktop/src/window/gtk/desktop.rs` |
| Title bar | None on a desktop that tiles (Hyprland, Sway, i3, niri, river) | `gtk/shell.rs` |
| Size | A tile narrower than 720 or lower than 420 pixels shows the cells and the formula bar only: the small form | `apps/dna-shell/src/workbook/host_desktop.rs` |
| Super keys | They are the desktop's. DNA Calc does nothing with one that reaches it. | `apps/dna-calc-preview/web/desktop-bridge.js` |

### Colors

- The theme gives the hues, DNA Calc keeps its contrast rule. A color that does not read on its ground moves towards white or black
  until it does (4.5 to 1, and 7 to 1 for the main text), and no further. `apps/dna-strand/src/desktop.rs` holds the rule, and
  a test holds all 32 themes that Omarchy ships to it.
- A window is dark when the theme's text is lighter than its background. The theme's own `mode` is not asked: Omiga Workbench calls
  itself light and has white text on blue.
- Omarchy's super-themes (version 4.7, not released on 2 January 2027) are one file, `theme.toml`. Omarchy writes `colors.toml` and
  `shell.toml` from it when the theme is set ([theming.md](https://github.com/omacom/omarchy/blob/quattro/docs/theming.md#themetoml)),
  so their colors arrive as any theme's do. For the title bars of floating windows see "The title bar" below.

### Font and edges

From the theme's `shell.toml` (`apps/dna-calc-desktop/src/desktop_shell.rs`), again at each change of theme:

- The font of the desktop's menus (`[font]`) writes everything of DNA Calc's own outside the cells and the formula bar. A theme can bring the file;
  the page opens it from the message with the theme. Letters that are higher or wider than Segoe UI's are drawn smaller, because the places in
  DNA Calc's windows are made for that font (`web/calcforms.js`, `themed`). Workbook forms (UserForms) keep the fonts of their author.
- The ground of its menus (`[popups] background`) is the ground of ribbon and panels, where the theme's text reads on it.
- The edges of buttons, pressed buttons, fields and menus (`[controls]`, `[popups]`): a line, or light and shade as in
  Omarchy 95. CalcForms draws them (`OxUseLook`). On a desktop with round corners light and shade become a line, as Omarchy does it.
- Omarchy writes a `shell.toml` for every theme. What only repeats its template is no wish of the theme, and DNA Calc keeps its own look.
- Edges made for menus that are light in a dark theme (Bound) are left out. Gradients, textures and pictures are not taken.
- The order is: the look of the view, then what the person set under Colors and spacing, then the desktop, then DNA Calc's own.
- A cell with a fill keeps its colors. On a dark worksheet black text without a fill takes the theme's text color, and another color
  that would not read there its nearest lighter shade (`apps/dna-grid/src/ink.rs`). The file does not change.
- Customize, "Use the desktop's colors" turns it off and on.

### The title bar

DNA Calc draws its own title bar, with commands, the workbook's name, Views and search in it. A window has one bar, and it is ours:

- Omarchy puts a bar over each floating window (its plugin `omarchy-hyprland-titlebars`). DNA Calc asks Hyprland, for its own windows only,
  to leave that bar off: the window rule `hyprbars:no_bar`, sent over Hyprland's socket at the start and after each reading of its settings.
  Nothing is written to the person's settings (`calc-platform-desktop`, `window/gtk/desktop.rs`, `draw_own_title_bar`).
- While the window floats, our bar moves it, a double click makes it large and small again, and the bar has the buttons that the theme
  lists, on the side the theme puts them (`apps/dna-calc-desktop/src/title-bar.js`). They do what Omarchy's buttons do, "tile" included.
  In a row of tiles there are no buttons, as Omarchy has none there.
- A super-theme's `[windows.titlebar]` in `theme.toml` gives the bar its colors, active and inactive, its picture, its font and the
  pictures of its buttons (`apps/dna-calc-desktop/src/desktop_bar.rs`). The bar stays 40 pixels high and keeps its order.
  Where the theme puts a plate under the title (Omac OS 9, Omiga Workbench), the picture fills the bar's free room only.
- If Hyprland doesn't take the rule, Omarchy's bar stays and ours has no buttons.
- Other desktops keep their own title bar.

### The small form

- Ctrl+Shift+F1 hides or shows the title row, the ribbon and the status bar, on every system. It is Excel's key for the same.
- A tight tile takes the small form by itself, and gives it up when the tile grows. The key overrides it for that size.
- Alt brings the ribbon back while the key tips are up. Alt+Q finds any command. Sheet tabs stay when there is more than one sheet.
- A message that the status bar would have shown stands over the cells.

### The command palette

Alt+Q, "Go to", lists commands and ribbon places as a person types. The arrow keys move over the list and Enter runs the marked
line. An address or a name of the workbook goes there.

### Keys

Omarchy's own keys use Super. These do not, and could take a key from a spreadsheet:

| Omarchy's key | In DNA Calc |
|---|---|
| Ctrl+Space (switches the input method; Hyprland passes it on) | Select column works |
| Alt+Space (only with dictation installed) | Not used by DNA Calc |
| Alt+Tab, Ctrl+Alt+Tab, Alt+Shift+Tab | The desktop's, as on Windows |
| Ctrl+Alt+Delete, Print, Alt+Print | Not used by DNA Calc |
| Super+C, Super+V, Super+X | Omarchy sends Ctrl+C, Ctrl+V, Ctrl+X, which work |
| Super+W | Closes the window. DNA Calc asks about unsaved changes. |

### The terminal

`dnacalc` is in the package too: `dnacalc tui` ([TERMINAL_APP.md](../design/front-end/TERMINAL_APP.md)) draws with the terminal's
16 colors, which Omarchy sets from the same theme, and has an entry of its own among the apps.

## The package

`deploy/linux/omarchy/`: the build recipe (`PKGBUILD`), `package.sh`, which makes the release files, and the page that presents it.
The release files are the ones of the Linux program (`deploy/linux/package-desktop.sh`) with that page. The name in the Arch User
Repository is `dna-calc-omarchy-bin`; it provides `dna-calc` and stands in the place of a general package of that name.

Releases have a tag `omarchy-v<version>` and are marked as early until someone has used one on a real Omarchy machine.

### The Arch User Repository

An entry there needs an account of the owner's. `package.sh` leaves the two files it takes, `PKGBUILD` and `.SRCINFO`. The steps:

1. Make an account at <https://aur.archlinux.org/register> and give it the public half of an SSH key.
2. `git clone ssh://aur@aur.archlinux.org/dna-calc-omarchy-bin.git`, which is empty until the first push.
3. Copy the two files into it, commit, and push to `master`.

Then Omarchy finds it under Install, AUR, and `yay -S dna-calc-omarchy-bin` installs it. Each release repeats step 3.

## The name

"Omarchy" is a registered trademark in the United States (No. 8250209). Its [brand page](https://omarchy.org/brand/) names an address
for partnerships and gives no rules for others. So:

- The name says only what the program is for. DNA Calc's name comes first.
- Omarchy's logo and artwork are not used.
- The page and the package say that it is independent and not endorsed.
- The owner writes to the foundation before a listing that Omarchy itself would make. If it objects, the package becomes
  `dna-calc-bin` for Arch, and nothing in the program changes.

## After the first release

In version 0.2.0 (25 December 2026), which has the same programs as DNA Calc for Linux 0.2.0:

1. Changes of a workbook in Git (dc-oknmw.2). `dnacalc text book.xlsx` prints names, cells and VBA code as saved, one line each, and
   `git diff` compares those lines. Nothing is calculated for it, so a file gives the same lines each time.
   `dnacalc --help` has the two lines that set Git up.
2. A skill for coding agents (dc-oknmw.3): [deploy/agent-skill/dnacalc](../../deploy/agent-skill/dnacalc/SKILL.md) says how to read,
   change and recalculate workbooks with `dnacalc`. The package puts it in `/usr/share/dna-calc/agent-skill`. It links nothing into a
   person's home; the page gives the command.
3. Add-ins: Office Add-ins with their panes and ribbon buttons, and add-ins in C, C# and Python built for Linux
   ([LINUX.md](../guide/LINUX.md#4-add-ins)).

In version 0.3.0 (26 December 2026), with the programs of DNA Calc for Linux 0.3.0: Excel-DNA's files in `/usr/share/dna-calc/excel-dna`, for
add-ins made for Windows, and a program that looks for newer versions but leaves the installing to pacman.

Not started: Vim-style keys, from the work on the terminal version.
