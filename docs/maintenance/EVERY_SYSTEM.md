# DNA Calc on every system

GitHub lends public repositories its standard machines at no cost. Govert asked on 28 December 2026 to make maximal use of them for
testing on Windows, Linux and the Mac. This page says what runs there and how to start and read it.

There is no Excel on these machines. So a run does not say whether DNA Calc matches Excel, except where Excel's answers are already
kept in this repository. It says whether DNA Calc is the same everywhere.

## The systems

| Name | Machine at GitHub | Processor |
|---|---|---|
| `windows-x64` | `windows-2025` | Intel or AMD |
| `windows-arm64-as-x64` | `windows-11-arm` | ARM, running the program for Intel: CalcVBA's machine code could not be built for Windows on ARM before 29 December 2026; `-F 'inputs[arm]=true'` builds DNA Calc for ARM itself |
| `linux-x64` | `ubuntu-24.04` | Intel or AMD. The others are compared with it |
| `linux-arm64` | `ubuntu-24.04-arm` | ARM |
| `mac-arm64` | `macos-26` for the tests, `macos-15` for the values and libraries | Apple M |
| `mac-x64` | `macos-26-intel` | Intel |

## The workflows

| Workflow | What for |
|---|---|
| `every-system` | On each system: all tests, the same questions with the answers compared, and the published libraries. The commands are in `tools/xtask/src/systems.rs` and `libraries.rs`; the workflow holds no test logic |
| `program` | The page in Chrome, Firefox and Safari, the window on Windows, the package for the Mac, the published Windows installer |
| `mac-numerics` | The last bits of the functions on the Mac, a program of its own |
| `dotnet-for-add-ins` | Which .NET add-ins get on a Windows machine without .NET |
| `visual-studio` | Visual Studio 2026 or 2022 opens an Excel-DNA project, starts the published DNA Calc with F5 and stops in the add-in |
| `excel-dna-templates` | What the full-featured templates of Excel-DNA make in C#, VB and F#: ribbon, message box, shortcut, menu, Excel's objects, and a PC with only .NET 10, only .NET 11 or none. The published DNA Calc, or with `page` this commit's |
| `long-run` | What grows when DNA Calc works on Windows for a long time: memory, handles, drawing objects. [Its README](../../tools/long-run/README.md) |
| `ci` | The old check of every push. It stays switched off, and starts by hand only |

`every-system` runs every night at about 02:40 in Johannesburg with the parts `tests` and `values` (owner, 2026-12-29). A scheduled task of the
project thread "Test DNA Calc on Windows, Linux, Mac" starts it, because GitHub's own clock starts nothing in this repository. The newest
result is its latest run:

```sh
gh api 'repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/runs?per_page=1' --jq '.workflow_runs[0] | [.conclusion, .head_sha, .html_url] | @tsv'
```

Start one by hand and read its page under Actions:

```sh
gh api -X POST repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/dispatches -f ref=master -f 'inputs[parts]=tests'
```

The parts of `every-system`, several with commas:

- `tests`: every test of the workspace, in three shares. A test program that writes nothing for half an hour is stopped, and
  `tests.log` says what each of its threads was doing. To try some packages on some machines:
  `-f 'inputs[only]=calc-host-vba' -f 'inputs[machines]=["windows-2025"]'`.
- `values`: cases of the workbook fuzzer; every workbook of this repository opened, recalculated and saved again; the engine's statement
  cases; the workbooks with Excel's answers; the models of the test bed through the library and the object model; printed pages; macros.
  A program built once writes each answer as a line, and the lines must be the same as those of `linux-x64`. Try one topic here with
  `cargo xtask systems values --only fuzzer --out <dir>`.
- `libraries`: the packages of a library release, installed as a person would, with the samples and
  guide pages of that release.

The parts of `program` are `browsers`, `window`, `mac` and `installer`; `open-update` is the half of `installer` that updates a DNA Calc with unsaved changes. `one-folder` tries
the installer of the new folder over the IDE alone and over 0.3.0, with small stand-in programs ([ONE_FOLDER.md](../plan/ONE_FOLDER.md)). `own-update` makes two versions of
DNA Calc and has the older one update itself, with the steps of "A trial on Windows" in `docs/architecture/APP_UPDATES.md`. `title-bar` uses
DNA Calc's title bar with the real mouse and keyboard (`tools/release/Try-TitleBar.ps1`) and keeps pictures. Its input `suite` chooses the `core` cases or the `full` ones.
Building the page takes nearly an hour, so a try can take the page of an earlier run, and one group of cases:
`-f 'inputs[parts]=safari' -f 'inputs[page]=<number of that run>' -f 'inputs[group]=classic'`. The files of a run are kept for 90 days.
For a case that fails now and then, `-f 'inputs[only]=[{"machine": "windows-2025", "browser": "firefox"}]' -f 'inputs[times]=20'` with the part `browsers` repeats it in
one browser.
The window's cases run with `--one-window`, since a second workbook otherwise gets a window that the driver doesn't see. With `--save-dir` the
program also opens no dialog of the system: nobody would answer it, and nothing calculates behind an open dialog.
Take the page of an earlier run only while the page and its cases haven't changed since. The window's cases go in twelve shares
(`--share K/12`) on four machines, because the page starts slower there with every group.

Safari's engine runs on Linux too: the quick way to look into a group that fails on the Mac. It is no substitute for the Mac, because
its driver loses a held Shift with the arrows, double clicks and downloads, so some cases fail only there. Install `webkit2gtk-driver`,
`libwebkit2gtk-4.1-0`, `xvfb` and `openbox`, start `Xvfb :77 -screen 0 1600x1300x24` with openbox on it, and then:
`DISPLAY=:77 PATH=$PWD/tools/webkit-on-linux:$PATH cargo xtask app smoke classic-preview --bundle <page> --browser safari --group <name>`.

The part `libraries` tries the packages of a release, `inputs[source]`. To try packages before they are released, give a commit and
let it make them first:

```sh
gh api -X POST repos/DnaCalc/DnaCalc/actions/workflows/every-system.yml/dispatches -f ref=master -f 'inputs[parts]=libraries' \
  -f 'inputs[source]=<commit>' -f 'inputs[build]=true'
```

The job "the systems compared" has the result: how many tests passed on each system, and each test that failed with the systems it
failed on. A test that failed once and then passed alone is listed under "now and then". `failures.md` in the files of each job has the reasons.

## The other repositories

CalcVBA and CalcForms each have an `every-system` of their own: all their tests on the same six systems, started by hand. Inputs:
`machines`, and `only` for some packages. Its page under Actions names each test that failed.

```sh
gh api -X POST repos/DnaCalc/CalcVBA/actions/workflows/every-system.yml/dispatches -f ref=master
```

`soft_x87` builds and tests its packages on six systems, started by hand too (`build.yml`, `-f ref=main`). Started on a tag
`v*` (`-f ref=v0.2.0`) it also makes the draft of that release.

## Rules

- Everything in a run can be read by anyone. Only our own code and test data that is already public: no real workbooks of other
  people, no formulas that crash Excel, nothing from a private repository, no names or addresses.
- No secrets and no signing keys (`own-update` makes a key for its trial and throws it away). Nothing is released or published from there.
- Every workflow in every repository of ours starts by hand, on purpose: never on a push, a tag, a pull request or GitHub's own
  clock (owner, 2027-01-01). The nightly run is started from its thread.
- Only the standard machines. The larger ones cost money.
- An account has 20 machines at once, 5 of them Macs, and 6 hours for a job. `every-system` takes at most two Macs and `mac-numerics` three.
