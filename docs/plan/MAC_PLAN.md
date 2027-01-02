# DNA Calc on the Mac: how to build it, what is missing, in which order

Written 2026-12-24, for a person or an agent who sits at a Mac and knows nothing of this project's history.
The code for it was first written and checked on Linux. It ran on a Mac for the first time on 2026-12-25, on one machine; what was seen
there, and what nobody has tried yet, is in [section 7](#7-results).

The work has two halves that do not wait for each other:

- **The program** (section 3): build it, open its window, make it a proper Mac program.
- **The numbers** (section 4): show that an M processor gives the same bits as Intel and AMD do elsewhere, see what Excel for Mac
  gives, and run the smart fuzzer there. A terminal is enough for most of it, and its first day has a plan of its own.

**We welcome help from anyone with a Mac**, both code and test results. You need no permission to start. Send code as a pull request,
and results as a pull request or an issue: [How to send us what you find](#how-to-send-us-what-you-find). A result is useful
also when it is a failure, or only the first step.

To repair faults in the engine and the page, for which a Mac needs no Excel: [issue 24](https://github.com/DnaCalc/DnaCalc/issues/24) says where
the list is and how to go about it.

If you have a day and a Mac with Excel, do section 2, step 1 of section 3, and then "The first day" in section 4. Write what
you find under "Results" at the end.

## How to send us what you find

**Test results.** Nobody here has a Mac, so one step tried on one Mac tells us something new. Do any step of section 3 or 4, and
send:

- the step, and the exact commands you ran;
- the Mac's model and processor (`sysctl -n machdep.cpu.brand_string`), the macOS version (`sw_vers`) and the commit (`git rev-parse HEAD`);
- for a run with Excel, its version from **Excel**, **About Microsoft Excel**, and whether it ran under Rosetta;
- what you saw: the last lines of the output, a screenshot, or the answers file, such as `answers-mac.tsv`.

Open an [issue](https://github.com/DnaCalc/DnaCalc/issues/new?title=Mac%20result%3A%20) whose title begins with `Mac result:`, or add a line to
the table in [section 7](#7-results) in a pull request. Please send no workbook that holds somebody's private data.

**Code.** Fork the repository, make a branch, and open a pull request against `master`. AGENTS.md describes how the project's own
people work: they push to `master` and keep a tracker. As a contributor from outside you need neither. What counts is this:

- One step or one repair in each pull request. It need not finish a step: a build that gets further than before is progress.
- Say what you ran on the Mac and what you saw. We cannot try it here.
- `cargo xtask check` should pass. Where it fails on a Mac for a reason of its own, say which part and send the pull request all the
  same. GitHub runs no tests on it; we run them on Linux and Windows before we merge.
- Windows and Linux must work as before. Put what only a Mac needs behind `#[cfg(target_os = "macos")]`.
- Use only public documentation and what you can observe from outside. Never take anything from a disassembled or debugged
  Excel, or from inside its installation ([the rule](CLEAN_ROOM.md)).
- The code comes under the project's [MIT licence](../../LICENSE). You may use an AI agent; you answer for what it wrote.

A large change, such as step 6 or 7, or a new way to do a thing: open an issue first, so that two people don't do the same work.

## 1. In short

DNA Calc is a spreadsheet program in Rust that opens, calculates, edits and saves Excel workbooks. Its model is Excel
for **Windows**, on every platform, the Mac included ([why](../design/MACOS_POLICY.md)). Do not imitate Excel for Mac.

There are two programs to bring to the Mac:

| Program | What it is | Mac state |
|---|---|---|
| `dnacalc` (`apps/dnacalc`) | A command line program. `dnacalc serve` also shows the full application in your browser | Runs: 1,436 of 1,436 formulas of the workbook of step 1 match. `serve` works in a browser. Of all 1,219 cases that can run in Safari, Safari 27 passed 1,213 on 2027-01-01 (GitHub's M Mac). Two of the other six were a crash, repaired and proven since; the rest were keys and one press that did not come as meant. 11 more cases are left out there: they press Option for Alt, which a Mac uses for characters, or turn the wheel with Ctrl |
| `dna-calc-desktop` (`apps/dna-calc-desktop`) | The application with its own window. Runs on Windows and Linux | Runs in its own window. Steps 5 to 7 say what it still needs |

**How the window program works.** The user interface is one web page (Rust compiled to WebAssembly, in
`apps/dna-calc-preview`). The window holds a web view that shows this page. The workbook is not in the page: it is in the
program itself, as native code. Page and program send each other messages. So a platform needs only a thin layer: a
window, a web view, file dialogs, message boxes, timers, HTTP. All of it is in one crate, `platform/calc-platform-desktop`:

| | Windows | Linux | Mac |
|---|---|---|---|
| Web view | WebView2 | WebKitGTK | WKWebView |
| Code | `src/shell.rs`, `src/webview.rs`, `src/dialogs.rs`, `src/winhttp.rs` | `src/window/gtk/` | `src/window/mac/` (520 lines) |
| Shared by Linux and Mac | | `src/window/{messages,webview}.rs`, `src/window/shim.js` | the same |

Linux and the Mac share most of it, and both use WebKit. When something fails on the Mac, first ask whether it works on
Linux; the Linux code beside it shows what is expected.

## 2. What you need

- A Mac with **Apple silicon** (M1 or later), macOS 14 or later, 16 GB of memory or more, 60 GB of free disk.
  Intel Macs are not a goal. One compiler step for a release page needs 11 GB of memory; the development
  build below needs much less.
- For steps 1 and 2 a remote Mac with only a terminal is enough. From step 3 you need its screen (screen sharing works).
- An agent that is to test the window needs two permissions for its terminal, in System Settings, Privacy & Security:
  Screen & System Audio Recording (for `screencapture`) and Accessibility (to send keys and clicks).
- An Apple Developer ID is needed only for step 7.

Install:

```sh
xcode-select --install                                   # Apple's compiler and SDK; Xcode itself is not needed
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Homebrew, from https://brew.sh, then:
brew install jq
```

The Rust version and the WebAssembly target come from `rust-toolchain.toml` by themselves. `wasm-bindgen` must have
exactly the version that `Cargo.lock` names:

```sh
grep -A1 'name = "wasm-bindgen"' Cargo.lock              # 0.2.117 when this was written
cargo install wasm-bindgen-cli --version 0.2.117 --locked
```

Get the source. Everything it needs is public: cargo fetches `DnaCalc/CalcVBA` and `DnaCalc/CalcForms` by itself, without a GitHub
account. To send a change later, fork the repository on GitHub and clone your fork instead.

```sh
git clone https://github.com/DnaCalc/dnacalc.git && cd dnacalc
```

[AGENTS.md](../../AGENTS.md) has the rules for working here. The ones you meet first: run `cargo xtask check` before you send
a change, never run two cargo commands at once in the same clone, product code is in
Rust, and a missing feature gives an honest error and never a pretended result.

## 3. The steps

Each step ends with something you can see, and each is worth sending by itself. A first build takes 10 to 20 minutes.

### Step 1: the command line program

```sh
cargo build -p dnacalc
target/debug/dnacalc --help
target/debug/dnacalc diff crates/calc-engine/tests/fixtures/dc_10y/oracle.xlsx
```

`diff` recalculates a workbook that Excel saved and compares each formula with Excel's own value. The same command on
Linux is the reference: the Mac must give the same count of matches and no others.

**Known obstacles**, from type-checking for `aarch64-apple-darwin` on Linux:

- None that the type check finds: every crate of `dnacalc` and of the window program passes it. (It found one in CalcVBA,
  repaired since.) Linking and running will find more; begin a new line here for each.
- Apple's `tan` is one unit in the last place low where our test took the system's answer as its reference. The test now
  names the exact bits; our own `tan` had them all along.
- A Mac's temporary folder is behind a link (`/var` is `/private/var`), so two spellings of one path differ. `dnacalc` compares
  full paths now when it saves.

### Step 2: the numbers and the tests

```sh
cargo test -p calc-func -p calc-engine -p calc-fml -p calc-doc
cargo test -p dnacalc
```

- **The numbers must match to the last bit.** A difference in the last bit is a real error. [Section 4](#4-the-numbers-on-an-m-processor)
  is about this and has the order to go in.
- One test of `xtask-harness` needs Python with Pillow and NumPy, and a Mac has no program named `python`. Give it one of its own:
  `python3 -m venv ~/paint-python && ~/paint-python/bin/pip install pillow numpy`, then
  `export DNACALC_PAINT_PYTHON=~/paint-python/bin/python` before `cargo xtask check`.
- Seen to fail now and then: `a_missed_clock_is_asked_again_as_another_question` (2 of 6 runs: a fast machine gives the same time twice) and
  `one_run_at_a_time_works_in_a_folder` (once). Two tests of `site::marketing` need a commit that a shallow clone lacks.
- A test that asserts what only Linux does fails here for that reason. Give it the Mac's branch
  (`#[cfg(target_os = "macos")]`) with what is right for the Mac. Never switch a test off to get past it.
- `cargo xtask check` must pass at the end. It is written for Windows and Linux; repair what it assumes.

### Step 3: the application in the browser

This shows the whole application on the Mac without our window, so it separates faults of the engine from faults of the
window.

```sh
rustup target add wasm32-wasip1                                   # rust-toolchain.toml does not name this one
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 DNACALC_WEB_PROFILE=dev \
  cargo xtask app bundle classic-preview --out target/page        # 10 to 20 minutes the first time
target/debug/dnacalc serve --assets target/page                   # prints an address; open it in Chrome, then in Safari
```

Safari uses the same engine as our window will. Try the list of step 4 in it.

The page's own cases run in Safari with `cargo xtask app smoke classic-preview --bundle target/page --browser safari --suite core`,
in an hour. Allow it first (Safari's settings, Developer, "Allow remote automation"), quit Safari, and leave its window in front
with the screen unlocked until the end: behind another window cases fail that otherwise pass.

### Step 4: the window

```sh
cargo build -p dna-calc-desktop --features window
target/debug/dna-calc-desktop --app --assets target/page
target/debug/dna-calc-desktop --app --assets target/page --open some.xlsx
```

What must work, in this order. It all works on Linux (2026-12-24), where these are the same lines of code or their twins.

1. The window opens, titled DNA Calc, with the ribbon and an empty sheet. **If it stays white:** start it with
   `--debug-port 1`, which switches on the web view's inspector (Safari, Develop menu), and read its console. Two likely causes:
   - The page has the address `dnacalc://dnacalc.app/`, which our program answers itself. WebKit may not treat a private
     scheme as secure, and then refuses the page some functions (`isSecureContext`, the clipboard, WebAssembly
     streaming, module workers). The way out is ready: serve the page from a loopback address as `dnacalc serve` does
     (`apps/dnacalc/src/serve.rs`; `platform/calc-platform-desktop/src/loopback.rs` has the door with its secret).
   - The page's content rules refuse something. The console names the rule.
2. Type `12`, `30`, `=A1*A2`, `=SEQUENCE(3,2)`: 360, and a block of six numbers.
3. Cmd+S or the disk icon asks for a name (`mac/dialogs.rs`), and the file opens again with File, Open.
4. Close the window with a change unsaved: it asks to save. Try all three answers, and the same with Cmd+Q and with
   Quit on the Dock icon.
5. Copy cells to TextEdit and back.
6. Open `crates/calc-host-vba/tests/fixtures/calcforms/planner.xlsm` with `--macros guarded`. Alt+Q, "Run macro...",
   `PlannerEntry.OpenPlanner`, Review, Run once: a form opens, and its buttons answer.
7. Resize the window while a macro runs or a large workbook calculates. Hold a menu open. Neither may stop the calculation.
   The event loop is `turn` in `src/window/mac/mod.rs`; its timer runs in the common modes for this.
8. Print (Cmd+P): the preview, then the system's own print window.

### Step 5: what makes it a Mac program

In order of how soon a person misses it:

1. **Cmd in place of Ctrl.** Today the page's commands listen for Ctrl, so Ctrl+B works and Cmd+B does not. The place
   is `key_input` in `apps/dna-kit/src/session.rs`: on a Mac give `ctrl: event.meta_key() || event.ctrl_key()` and
   `meta: false`. The page can tell from `navigator.platform` once, at its start. Also search for `ctrl_key()` without
   `meta_key()` beside it. Menu and key tip texts that say Ctrl should then say the Cmd sign.
   Cut, copy, paste and select all already go through the Edit menu that `mac/shell.rs` makes.
   *Done: `apps/dna-kit/src/mac.rs`. Ctrl works too, as before.*
2. **Opening a file from Finder.** Finder does not pass a file as an argument; it sends the event
   `application:openURLs:`. Handle it in `Delegate` in `mac/shell.rs`, give it a handler as `set_close_handler` has, and
   in `apps/dna-calc-desktop/src/app.rs` treat it as `--open`. It can arrive before the page is ready: keep it until then.
   *Done, and tested by calling the handler (`platform/calc-platform-desktop/tests/mac_loop.rs`). A double-click in Finder itself is untried.*
3. **The menu bar.** The application menu, File, Edit, View, Window and Help, with what a Mac's person looks for there: Settings,
   Open Recent, Undo, Find, Full Screen, the list of windows. Items run the page's own commands. Do not move the ribbon into it.
   *Done (`mac/shell.rs`).*
4. **Alt and Option.** Excel's Alt key tips clash with Option, which types characters on a Mac. Leave the key tips off
   on a Mac until someone decides otherwise, and see that Option still types.
   *Done in code and in a unit test; not tried by hand with each keyboard layout.*
5. **Trackpad, Retina and dark mode.** Smooth scrolling, pinch, sharp text on a screen of scale 2, and the window moved
   between two screens of different scale.
   *Scrolling, pinch and a second screen are tried by hand (section 7). Not tried: a screen of scale 1 beside one of scale 2, and dark mode.*
6. **Input methods.** Japanese or Chinese input in a cell and in the formula bar; press and hold for accents.
   *Press and hold works in a cell. Not tried: Japanese, Chinese, and the formula bar.*
7. **Fonts.** Workbooks name Calibri and Aptos, which a Mac lacks. Office keeps its fonts inside its own programs, so
   other programs lack them there too. The page then takes fonts of the same widths where we ship them.
   *Done: the page loads Carlito (`web/boot.js`), and Cambria, Consolas and Segoe UI have stand-ins that every Mac has. On a
   Mac without them, AutoFit gave each text its room at 11 points and 100%, on a screen of scale 1. Not compared with a
   Linux computer.*

8. **The window itself.** The page draws the one title bar, as on Windows, and the system's three buttons stand in it
   (`mac/title_bar.rs`). The red button has a dot while changes are not saved, a question about a workbook hangs on its
   window, and the window opens where it was left. The icon `apps/dna-strand/icons/dna-calc-mac.svg` has Apple's shape.
   *Done. `deploy/mac/try-window.sh` tries it with mouse and keys on a Mac that nobody works at, and takes pictures (the part `mac` of
   `program.yml`).*

### Step 6: macros, native libraries and add-ins

Macros in VBA run through the interpreter and should work after step 4. The rest needs work, all of it in places that
say Linux today:

| What | Where | What to do |
|---|---|---|
| `Declare` into native libraries | `crates/calc-vba/src/runtime/spreadsheet.rs`, the three `target_os = "linux"` | *Done: `foo.dll` in a workbook looks for `foo.dylib` and `libfoo.dylib`, and at Unguarded every function may take `AddressOf`, as in Excel ([PORTABLE_EXECUTION.md](../design/PORTABLE_EXECUTION.md), 4.3)* |
| Add-ins in C, built for the Mac | `crates/calc-xll-host/src/sys/unix.rs`; the `cfg`s in `apps/dnacalc/src/{application_addins,lib,mounts,cells}.rs` | The Mac has no `dl_iterate_phdr`: list loaded libraries with `_dyld_image_count` and `_dyld_get_image_name`, stack limits with `pthread_get_stackaddr_np`. *Done: the application and `dnacalc` load them* |
| COM objects inside the process | `crates/calc-com-host/src/sysv.rs` (Intel's calling convention only) | Write the ARM one, or leave it refused; no add-in needs it yet |
| VBA's compiler to machine code (JIT) | `default_backend` in `crates/calc-vba/src/lib.rs` | *Done: macros run on it on Apple's processors too. CalcVBA's own 194 tests of it pass there. The three places in `calcvba-jit/src/native.rs` that take "System V" to mean "not Windows" only serve the export of a project as a native library. A signed program needs an entitlement for it (step 7). The forms library is compiled when the first form opens, which takes 0.2 seconds: CalcVBA stores ready code for x86-64 only* |
| Office Add-ins, and all add-in managing | A thread of its own works on this for Linux | Take over what it did; Linux and Mac follow one rule |

Windows' own `.xll` and `.dll` files, COM add-ins and RTD servers never run on a Mac. They are refused with a message.

**To decide: files from the internet.** Windows marks a downloaded file with a `Zone.Identifier` stream, and its macros stay blocked until
the person unblocks it. A Mac marks it with the attribute `com.apple.quarantine` instead, which `platform/calc-platform-desktop/src/origin.rs`
does not read. So a downloaded workbook counts as a local one: its macros don't run by themselves, but one click enables them. Programs
in Apple's sandbox put the same mark on files they only saved, so blocking on it would also stop some of a person's own files.

### Step 7: package and sign

`deploy/mac/package.sh` does this, with the local signature. `deploy/linux/package-desktop.sh` was its model: it builds the page
block and the program, collects the licences and packs them. It makes:

```
DNA Calc.app/Contents/
  Info.plist                 CFBundleIdentifier com.dnakode.dnacalc, CFBundleExecutable dna-calc-desktop,
                             LSMinimumSystemVersion, NSHighResolutionCapable, CFBundleDocumentTypes for xlsx, xlsm, xlsb, csv
  MacOS/dna-calc-desktop     release build with the page inside: DNACALC_CALC_PAGE=<block> cargo build --release
                             -p dna-calc-desktop --features window
  Resources/DNA Calc.icns    from apps/dna-strand/icons/dna-calc.svg, with sips and iconutil
```

and puts it, with a link to `/Applications`, into `DNA-Calc-<version>-macos-arm64.dmg` (`hdiutil create`). The page
block is `cargo xtask app bundle classic-preview --pack target/calc-page.block`; it needs 11 GB of memory and about half an hour.

**Without a certificate** the program runs on the Mac that built it, and elsewhere after the person allows it in System Settings.
That is enough for everything above. `codesign --force --sign - "DNA Calc.app"` gives it the local signature that
Apple silicon asks for.

**With one.** Signing and publishing are the owner's steps, never an agent's. `deploy/mac/sign.sh` does them, on Windows, Linux or a
Mac: it signs with the owner's "Developer ID Application" certificate, has Apple check the program (notarization), fixes
Apple's answer to it, and packs a `.zip`. What it needs stands at its top. On a Mac that has downloaded the result,
`spctl --assess --type execute --verbose "DNA Calc.app"` says whether it opens without a question.

The entitlements (`deploy/mac/entitlements.plist`, which `package.sh` uses too) are `com.apple.security.cs.allow-unsigned-executable-memory` and, so that people's own add-ins can load,
`com.apple.security.cs.disable-library-validation`. **Without the first, macOS ends the program at its first macro** (tried
with the hardened runtime and a local signature). The narrower `com.apple.security.cs.allow-jit` is not enough: it covers
memory asked for with `MAP_JIT`, and Cranelift 0.133 asks without it. With `Backend::Interpreter` in `default_backend` the
first is not needed. Read
Apple's current page on notarization before the first try: `sign.sh` was tried with a certificate of its own making, and not with Apple.

Done when the `.dmg` from a download opens on a Mac that has never seen DNA Calc, installs by dragging, and opens a
workbook with a double-click.

## 4. The numbers on an M processor

This is the other half of the Mac work, and as large as the window. It needs only a terminal, except where Excel is
opened. DNA Calc claims Excel's answers to the last bit. On an M processor nobody has yet shown that they are the same.

### Why an M processor is a special case

Excel for Windows calculates with the **x87** unit of Intel and AMD processors: it works with 80-bit numbers and rounds
to 64 bits when it stores one. So most arithmetic is rounded twice. Four x87 instructions (2^x - 1, logarithm,
arctangent, tangent) also give different last bits on Intel and on AMD. An M processor has no x87 at all, and no 80-bit
numbers. Whoever wants those bits there has to calculate them in software.

DNA Calc does, in `crates/calc-func/src/ported/excel_numeric/soft87.rs`, with a model of AMD's four instructions and one
of Intel's ([design](../design/x87-in-calc-func.md)). On an M processor:

| The setting `processor` | Calculates as | On an M processor |
|---|---|---|
| Default | on x86 the machine's own processor, elsewhere AMD, and on an Apple processor Intel (Govert, 27 December 2026) | the software Intel model |
| AMD, Intel | that maker's processor | the software model, as on every other machine |
| This | the machine's own x87 | refused: there is none |

So AMD and Intel must each give **the same bits on the Mac as on Linux and Windows**. That is question 1.
Questions 2 and 3 use the Mac to learn something new:

| | Question | Needs Excel for Mac |
|---|---|---|
| 1 | Do our own calculation and its AMD and Intel models give the same bits on an M processor? | no |
| 2 | What are the last bits of Excel for Mac, which runs there without x87? | yes |
| 3 | What does the smart fuzzer find on the Mac? | first part no, second part yes |

### What is known already

Measured on 2026-12-24 on an **emulated** ARM processor (Linux, `qemu-aarch64`), against x86-64 Linux on an Intel processor:

| | Result |
|---|---|
| The tests of `calc-func`, with Excel's recorded answers | all pass: 936 and 1,323, one left out on every machine |
| 52,409 questions the fuzzer chose on 480 functions, each as Default, AMD and Intel | the same bits in all three |
| The 222 questions where Intel and AMD differ | ARM gives AMD's answer to 222 as Default and as AMD; as Intel it gave Intel's to 221, as x86-64 did then. x86-64 gives all 222 since 2026-12-27, and ARM has not been asked again |
| The type check of all this for `aarch64-apple-darwin`, the fuzzer and its tools included | passes |

So the rules of ARM arithmetic are not the problem. An emulator is not an M processor, though, and Linux is not macOS: Apple's compiler
settings, linker and libraries, and the speed, are what the Mac has to show.

Measured on 2026-12-26 on a **real** M processor (M3 Ultra, macOS 27.3, Excel for Mac 16.118.1; reported in
[issue 6](https://github.com/DnaCalc/DnaCalc/issues/6), not repeated by us):

| | Result |
|---|---|
| 51,882 questions, the ARM build against the Intel build under Rosetta | as AMD and as Intel the same bits in all. As Default 133 differ in the last bits: there the Intel build uses Rosetta's x87 and the ARM build our AMD model |
| Excel for Mac, `tools/arm-batch` | rounds **once**, 224 of 224, native and under Rosetta. So it is the program, not the processor |
| Excel for Mac, SIN, COS, TAN, LN, EXP, ATAN | the bits of Apple's mathematics library, 281 of 281, both native (its ARM half) and under Rosetta (its x86-64 half) |
| Excel for Mac, ASIN, ACOS, ACOTH | not Apple's `asin`, `acos`, `atanh(1/x)`: 44 of 66 agree native. Explained since: they are Excel for Windows' own formulas, each step rounded once, with Apple's `atan` and `log` ([APPLE-LIBRARY.md](../../tools/mac-numerics/APPLE-LIBRARY.md)) |
| Large arguments of COS and TAN, 25 questions | Excel for Windows is further from the true value, by up to 3e-11 of it: its answers are those of a reduction with pi of 64 bits (checked here with 300 bits). Excel for Mac has Apple's |

| The same questions as AMD and as Intel on an Intel processor (Linux, family 6 model 207), against the M3's answers | the same bits in all 51,882, both ways |

All 133 are among the 222 questions chosen because Intel and AMD differ there; on the other 51,660 nothing differs. On the 222
Rosetta gives our Intel model's answer 132 times, AMD's 89 times and neither once. The tester's counts were made again from the files.

Excel for Mac's answers, with their values, and 1,698 questions to ask it next, most of them statistical and financial, are in
[tools/mac-batch](../../tools/mac-batch/README.md).

Measured on 2026-12-28 by us, on GitHub's machines (the workflow `mac-numerics`, [tools/mac-numerics](../../tools/mac-numerics/README.md)):
macOS 15 and 26 on an M processor and under Rosetta, macOS 26 on an Intel Mac, Linux and Windows on x86-64 and on ARM.

| | Result |
|---|---|
| 100,000 questions to 62 functions, each as Intel and as AMD; 23 million plain operations; number text; dates in 23 calendars | the same bits on all of them |
| Two operations Rust leaves open | they differed and are repaired: ARM gives the other one of 0 and -0 as the larger, and whole powers on Windows are the C runtime's `pow`. `calc_value::SameBits` answers for both |
| Sines, logarithms and powers of the system's library | they stood in the Persian calendar, a depreciation, chart axes, trendlines, shapes and an old password check; repaired. A test of `xtask` keeps them out |
| Questions the fuzzer chose for every function | 207,739 questions, each as Intel and as AMD: the same bits on Linux and Windows, on ARM (Linux), on an M processor (macOS 15 and 26), under Rosetta and on an Intel Mac. As Default both Macs give Intel's answers, and so does a Windows machine with an Intel processor; Linux gives AMD's (222 questions of each of the four files differ between the two) |
| The tests of `calc-value` and `calc-func` | pass on Linux and Windows, x86-64 and ARM, on the Intel Mac and under Rosetta. On an M processor they pass on macOS 15 (GitHub) and on the M3 Ultra above |
| One hour of search on an M processor for a question to which the ARM build and the Intel build under Rosetta answer otherwise, both as Intel (`hunt`) | 379,982 questions, none found. One kept answer of VSTACK seemed to change: it has more than 70 rows, so on the search's sheet it is `#SPILL!` above another question and an array as the last one. That was a fault of the search, repaired since |
| Excel's 4,981,510 recorded answers, as AMD | the answers are the same to the bit on Linux x86-64 and ARM, Windows, an Intel Mac and an M processor (macOS 15). Of 170,497 formulas in cells, calculated as Default, 4 differ on the M processor: there Default is Intel, and Excel's answers come from an AMD machine (BETA.DIST, DOLLARDE twice, DOLLARFR) |
| The Windows build for Intel on a Windows ARM machine | it gave other last bits (5,460 cells of 3.4 million), because x87 keeps 53 bits there. Repaired: it now calculates in software, as an ARM build does ([x87-in-calc-func.md](../design/x87-in-calc-func.md)). Since then 0 of the 3.4 million differ, and the tests of `calc-func` and of CalcVBA's arithmetic pass there |
| Our Intel model against a real Intel Mac and a new Xeon | 0 of 4,194,304 answers differ, on each |
| Apple's library | [APPLE-LIBRARY.md](../../tools/mac-numerics/APPLE-LIBRARY.md) |

**The cost.** Nanoseconds for one call of a function through CalcFunc, all x87 arithmetic in software as on ARM, measured on an
Intel server (2.1 GHz, 27 December 2026), not on a Mac. "Native" is an estimate: a call that does no arithmetic, and
the machine's library function (6 to 12 ns). To measure
it on a Mac: `cargo run --release -p calc-func --example processor-speed`.

| | LN | EXP | SIN | COS | TAN | ATAN | PMT | NORM.S.DIST | BINOM.DIST | SUM of three |
|---|---|---|---|---|---|---|---|---|---|---|
| Intel | 960 | 1,417 | 1,729 | 1,711 | 1,576 | 2,130 | 2,713 | 2,531 | 9,431 | the same |
| AMD | 625 | 554 | 681 | 663 | 531 | 754 | 1,816 | 1,978 | 7,434 | the same |
| Native, estimated | 180 | 180 | 185 | 185 | 190 | 185 | not known | not known | not known | not known |

The same on the M3 Ultra (27 December 2026, issue 6), the middle one of three runs. Here "native" is the call of ABS on that Mac (about 0.1
microseconds) and Apple's library function (2 to 4 ns), so it is an estimate too:

| | LN | EXP | SIN | COS | TAN | ATAN | PMT | NORM.S.DIST | BINOM.DIST | SUM of three |
|---|---|---|---|---|---|---|---|---|---|---|
| Intel | 384 | 955 | 1,121 | 1,124 | 1,026 | 1,586 | 1,610 | 1,779 | 4,415 | 154 |
| AMD | 308 | 292 | 378 | 384 | 284 | 430 | 1,016 | 1,272 | 3,105 | 155 |
| Native, estimated | 100 | 100 | 100 | 100 | 100 | 100 | not known | not known | not known | not known |

So on the M3 100,000 cells of LN take 0.04 seconds as Intel and of TAN 0.1, against about 0.01 as native. Sums, products and lookups do not
reach the four instructions and cost the same as Intel and as AMD.

### One Mac holds several witnesses

Apple's **Rosetta** runs programs made for Intel Macs, and it does the x87 unit in software, with all 80 bits
([an analysis](https://dougallj.wordpress.com/2022/11/09/why-is-rosetta-2-fast/)). It is there up to macOS 27
([Apple](https://support.apple.com/en-us/102527)), so use it while it lasts. Install it with
`softwareupdate --install-rosetta`. That gives four witnesses on one desk:

| Witness | How to get it | What it tells |
|---|---|---|
| DNA Calc for ARM | the ordinary build | question 1 |
| DNA Calc for Intel, under Rosetta | `rustup target add x86_64-apple-darwin`, `--target x86_64-apple-darwin` | a second machine to compare with, without a second machine. Its Default uses Rosetta's x87 |
| Excel for Mac | [native since 16.55](https://support.microsoft.com/en-us/office/use-office-for-mac-powered-by-apple-silicon-18db14f2-4abc-4d93-96a4-72a01f6e9721) | question 2 |
| The same Excel under Rosetta | Finder, Get Info, "Open using Rosetta". Only while Microsoft ships both halves: `lipo -archs "/Applications/Microsoft Excel.app/Contents/MacOS/Microsoft Excel"` must name `x86_64` | whether a difference comes from the processor or from Excel for Mac being another program |

Rosetta's answer to the four open instructions is Apple's own. It need not be Intel's or AMD's, so call it "Rosetta" and never "Intel".

### The first day

Each row gives a result by itself. Steps 1 to 3 need no Excel. The times are guesses.

| | Do | Time | You then know |
|---|---|---|---|
| 1 | The function tests, below | half an hour, mostly compiling | whether the recorded Excel answers come out on an M processor |
| 2 | The same questions to two builds | an hour | whether all three settings give the same bits, on more than 50,000 questions |
| 3 | The speed | ten minutes | whether software x87 is fast enough there |
| 4 | The arithmetic workbook in Excel for Mac | ten minutes | **whether Excel for Mac rounds once or twice.** Nobody here knows, and everything after it depends on it |
| 5 | The Intel workbook in Excel for Mac | ten minutes | whether its functions follow AMD, Intel or neither |
| 6 | Steps 4 and 5 with Excel under Rosetta | twenty minutes | which part of a difference is the processor's |

**1. The function tests.**

```sh
cargo test -p calc-func --profile fuzz
```

They hold Excel's recorded answers for every function and compare bits. All must pass, as they do on an emulated ARM
processor. A test that fails here and passes there points at Apple: its mathematics library, its linker, or the processor.

**2. The same questions to two builds.** The fuzzer picks the questions, a file carries them, and no Excel is asked:

```sh
cargo xtask fuzz smart questions --out /tmp/q.jsonl
cargo xtask fuzz smart answer < /tmp/q.jsonl > /tmp/arm.jsonl
# the same source built for Intel, run by Rosetta (or on a Linux or Windows machine at the same commit):
cargo build --release -p xtask-harness --target x86_64-apple-darwin
target/x86_64-apple-darwin/release/xtask-harness fuzz smart answer < /tmp/q.jsonl > /tmp/x86.jsonl
cargo xtask fuzz smart same /tmp/q.jsonl /tmp/arm.jsonl /tmp/x86.jsonl
```

Every question is asked three times: Default, Amd and Intel. `same` ends with an error if Amd or Intel differ anywhere:
that is a fault of ours. Lines under Default may differ in the last bit against a machine that has an x87, or Rosetta's.

**3. The speed.** On x86 the AMD model costs 1.7 to 3.2 times the processor's own instructions and the Intel model
3.8 to 10 times. An M processor also does the ordinary additions and products of these chains in software. Measure
`cargo xtask bench` on the Mac for ARM and under Rosetta, and note seconds and Mac model. Do not make it faster on that day: any
change to arithmetic needs the counts of AGENTS.md.

**4 to 6. Asking Excel for Mac.** No service or script of ours reaches Excel on a Mac: `tools/excel-service`,
`tools/excel-session` and `ask.ps1` use COM, which only Windows has. A workbook needs none of that:

```sh
cargo xtask cells book write tools/arm-batch/questions.tsv /tmp/arm.xlsx
cargo xtask cells book write tools/intel-batch/questions.tsv /tmp/intel.xlsx
osascript -e 'quit app "Microsoft Excel"'       # a new Excel calculates by itself, see below
open -a "Microsoft Excel" /tmp/arm.xlsx        # wait a few seconds, then File, Save As: arm-saved.xlsx
cargo xtask cells book read arm-saved.xlsx tools/arm-batch/questions.tsv answers-mac.tsv
```

The files hold formulas without values, so Excel calculates each one when it opens the file, and saves the answers with all digits
(a saved number reads back as the same 64 bits). Start with no workbook open: Excel takes the
calculation mode from the first one, and with "manual" these files get no values, without a message (this happened on a PC). `read` refuses a file without
values, and one in which Excel read a given number as another. It prints how many answers are as each column of the list
says, and which Excel answered. On a Windows PC with an AMD processor
both workbooks went through Excel on 2026-12-24, and every answer was as expected: 224 of 224 twice rounded, 222 of 222 as AMD. On a Mac this is untried. It works the same for Excel on an Intel PC, on a Windows PC with an ARM processor and in a browser.

- `tools/arm-batch`: 224 calculations with + - * /, SQRT, SUM and SUMPRODUCT whose last bit shows the way of rounding.
  They were searched for: about one calculation in 3,000 to 7,000 with such numbers shows it.
- `tools/intel-batch`: 222 questions where an Intel processor answers otherwise than AMD, and 336 ordinary ones.

Read the first one so:

| Excel for Mac answers | It means |
|---|---|
| all as `extended_then_double` | It imitates the x87 on ARM. Then DNA Calc is right on a Mac as it is |
| all as `double_only` | It calculates with plain 64-bit numbers. This is the likely one, because on Apple's ARM a C program's `long double` [has only 64 bits](https://gcc.gnu.org/pipermail/gcc-bugs/2022-October/800546.html). It would also explain 6 of 40 web workbooks whose saved values are rounded once |
| + and * one way, SUM or SUMPRODUCT neither | It adds in another order, several numbers at once, or with fused multiply-add. Ask more: two, three, four numbers |

If the functions of the second one are neither AMD's nor Intel's, compare them with Apple's own mathematics library: Rust's
`f64::ln`, `exp`, `tan` call it on a Mac. A function that agrees there on all questions is explained.

### The days after

**7. All recorded answers (no Excel).** `CalcFunc-Evidence` holds many more than the tests do. Clone it beside this
repository and compare the table with the one Linux writes at the same commit; about 15 minutes on Linux:

```sh
git clone --depth 1 https://github.com/DnaCalc/CalcFunc-Evidence.git ../CalcFunc-Evidence
cargo xtask witness judge --bank full --report /tmp/mac-witness.json      # always with --report
cargo xtask corpus --oracle                                               # whole workbooks
```

**8. The smart fuzzer without Excel.** Its [design](../design/function-fuzzer.md) builds CalcFunc with a counter for each
place in the code, which was a Linux build only. `tools/xtask/src/covered.rs` now does the same on a Mac: for
`aarch64-apple-darwin` the compiler writes the same counters and hands them over in the same way (seen on Linux). **Nobody has linked it**.
If the linker fails there, take `macos` out of `covered::run`; the fuzzer then runs without counters and says so.

```sh
cargo xtask fuzz smart explore PMT LN                 # must say that about 110,000 places are counted
cargo xtask fuzz smart run --against target/x86_64-apple-darwin/release/xtask-harness \
  --folder ~/fuzz-mac-x86 --minutes 60 --excel-seconds 3600
```

`--against` puts another build in Excel's place, here the one under Rosetta: the fuzzer hunts for calls where the two
differ and makes each as simple as it can. That searches where step 2 only samples. Differences of the four
instructions are expected; anything else is ours. `PROGRAM` can also be a small script that runs `ssh linux-box .../xtask-harness "$@"`.

**9. The smart fuzzer with Excel for Mac (needs Excel and new code).** The fuzzer asks through the trait `Excel` in
`tools/xtask-harness/src/fuzz/smart/excel.rs`: a sheet of up to 128 cases in, answers out. Write a second implementation
beside `Live` that makes a workbook (`Case::place` lays a case out, `cell_book.rs` shows how to write and read one), has
Excel open, calculate and save it, and reads it. To drive Excel try AppleScript first (`osascript`; Script Editor shows the
commands Excel offers). macOS asks once whether the terminal may control Excel. Excel for Mac is sandboxed and may ask before it opens a file outside its
own folders, so keep the files in one folder and allow that once. Before the first run:

- Decide what is compared. If step 4 says "rounds once", long calculations (interest, distributions) will often differ from ours
  in the last bit, and those findings would bury the others. Count last bits apart then, and hunt for answers that are really different.
- Keep the answers in a store of their own, with `Excel for Mac`, its version and the Mac's processor in the settings. **Never** put them among
  Excel's recorded answers: those are Excel for Windows, which stays the reference.
- One Excel at a time, and never the formulas in `crates/calc-func/excel-hangs.json`.

### What to watch for

Checked in the source on 2026-12-24. Look here first when bits differ.

| On ARM | In our code |
|---|---|
| **Fused multiply-add.** C compilers may join `a*b+c` into one step on ARM, with one rounding | Rust never does so by itself. `mul_add` is written out only where Excel's own runtime uses it (`crt_libm.rs`, `crt_pow.rs`, `double_double.rs`) and gives the same bits everywhere |
| **The system's mathematics library.** Apple's `sin`, `exp`, `log`, `pow` have other last bits than Linux' or Windows' | No worksheet function returns one. `f64::sin` places new moons and the like in `format/calendars.rs`, `exp` and `ln_1p` serve a limit with a wide margin in `depreciation_family.rs`. Outside functions the axes of charts (`chart.rs`) and trendlines (`trendline.rs`) use them, which nothing stores in a cell. (The fill handle's trends did until 26 December 2026.) |
| **NaN.** ARM makes a NaN with a positive sign, x86 a negative one | No cell holds a NaN. It matters only to code that looks at a NaN's bits |
| **Very small numbers.** Some systems flush them to 0 | macOS does not by default. The tests hold recorded answers down there |
| **A number too large for an integer** | Rust gives the largest integer on both |
| **Order of threads** | The same results on all, but a Mac has fast and slow cores. Compare one thread with many when a workbook, not a function, differs |

VBA's own `Exp`, `Sin` and `Log` have their own code in the CalcVBA repository. Its tests have not been run on ARM.


## 5. What the owner must decide or supply

1. Who has the Mac, and whether an agent may use its screen.
2. The Apple Developer Program membership (a yearly fee) and the name on it. Only for giving the program to others.
3. **An Excel for Mac, signed in to Microsoft 365**, on that Mac, for steps 4 to 6 and 9 of section 4. The other steps do without it.
4. **Whether DNA Calc should also offer Excel for Mac's own last bits**, as a third setting beside AMD and Intel. Decided for now (Govert, 27 December 2026):
   not at this stage, and the option stays open. A credible one needs far more tests on Macs. On a Mac we emulate Excel for Windows on Intel by default, or on AMD.
   Meanwhile Excel for Mac's own answers are collected in `tools/mac-batch`. For it: a Mac user sees the same digits in both programs. Against it: the reference is
   Excel for Windows, with no Mac flavour for now (policy, rule 6), and it means a second set of recorded answers for every
   function.
5. Publishing. Nothing goes on a website, a release page or Homebrew without the owner's yes.

Already decided ([MACOS_POLICY.md](../design/MACOS_POLICY.md), section 7): the Mac behaves as Excel for Windows; Apple
silicon only; a download and not the App Store; code allowed on Linux is allowed on the Mac.

## 6. If you have no Mac

### The numbers, on an emulated ARM processor

On Debian or Ubuntu. The tests take about 7 minutes this way, the fuzzer's questions about 20:

```sh
sudo apt install gcc-aarch64-linux-gnu g++-aarch64-linux-gnu qemu-user libc6-dev-arm64-cross
rustup target add aarch64-unknown-linux-gnu
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER="qemu-aarch64 -L /usr/aarch64-linux-gnu"
cargo test --target aarch64-unknown-linux-gnu --profile fuzz -p calc-func
```

`cargo build --target aarch64-unknown-linux-gnu --profile fuzz -p xtask-harness` makes the program for `fuzz smart answer`. Use the profile
`fuzz`: an unoptimised build is too slow in an emulator.

### The window, by type check

The Mac code can be type-checked on Linux. No Apple SDK is needed, since nothing is linked. C code has to
be skipped, so a stand-in takes the place of the C compiler:

```sh
rustup target add aarch64-apple-darwin
cat > /tmp/fakecc <<'E'
#!/bin/bash
while [ $# -gt 0 ]; do [ "$1" = -o ] && : > "$2"; shift; done
E
printf '#!/bin/bash\nfor a in "$@"; do case $a in *.a) printf "!<arch>\\n" > "$a";; esac; done\n' > /tmp/fakear
chmod +x /tmp/fakecc /tmp/fakear
CC_aarch64_apple_darwin=/tmp/fakecc CXX_aarch64_apple_darwin=/tmp/fakecc AR_aarch64_apple_darwin=/tmp/fakear \
  cargo check --target aarch64-apple-darwin --target-dir /tmp/mac-check \
  --config 'target.aarch64-apple-darwin.ffi.rustc-link-lib=["ffi"]' \
  -p dna-calc-desktop --features window
```

Run it after each change in `platform/calc-platform-desktop`. It finds wrong types and missing functions. It cannot find
what goes wrong at run time, and Objective-C has much of that.

## 7. Results

Add a line for each step you did: date, macOS version, Mac model, commit, what you saw.

| Date | Step | Machine | Commit | Result |
|---|---|---|---|---|
| 2026-12-24 | section 4, steps 1 and 2 | Linux, emulated ARM | see history | all tests pass; 52,409 questions, no bit differs |
| 2026-12-24 | type check (section 6) | Linux | see history | `dna-calc-desktop` with its window and `dnacalc` with its tests pass |
| 2026-12-25 | type check (section 6) | Linux | ed2c9da14 | the same two pass |
| 2026-12-26 | step 1 | Mac with M3 Ultra, macOS 27.3 | 71f699463, with changes | `dnacalc diff` of the workbook there: 1,436 of 1,436 match, none refused |
| 2026-12-25 | step 2 | Mac with M3 Ultra, macOS 27.3 | bc1ca910d, with changes | the first run of all tests, without the window: 8,150 pass, 19 fail, 29 left out. Thirteen of the 19 are repaired, their tests rerun; the other six are not about the Mac |
| 2026-12-26 | step 2 | Mac with M3 Ultra, macOS 27.3 | 71f699463, with changes | `cargo xtask check` passes: 3,006 pass, none fails, 17 left out. A run before it had three failures: the Python of step 2 was missing, and two tests that fail now and then. The whole set of tests was not run again |
| 2026-12-25 | step 4 | Mac with M3 Ultra, macOS 27.3 | bc1ca910d, with changes | 1, 2, 4 and 6 work, and Save and Save As. The window stayed blank at the very first start and at none of the 16 after it; the cause is not known. Not tried: 5 (copy to TextEdit), 7, 8 (print) |
| 2026-12-26 | step 4 | Mac with M3 Ultra, macOS 27.3 | a5d8dbbf5, with changes | two workbooks, each in its own window: File, New; closing the newer one; Quit with a change asks, Cancel keeps both, Don't Save ends the program |
| 2026-12-26 | step 5 | Mac with M3 Ultra, macOS 27.3 | a5d8dbbf5, with changes | 1 to 4 written, in a pull request of its own. Not tried: a double-click in Finder, trackpad, two screens, input methods |
| 2026-12-26 | step 7 | Mac with M3 Ultra, macOS 27.3 | a5d8dbbf5, with changes | `deploy/mac/package.sh`, in a pull request of its own, makes the program and a disk image of 83 MB, with the local signature. That build starts and quits; the one of the day before, from bc1ca910d, also calculated, ran the form of step 4 and saved. Not tried: any other Mac |
| 2026-12-26 | section 4, steps 2 and 3 | Mac with M3 Ultra, macOS 27.3 | 6d376b280 | AMD and Intel: 51,882 of 51,882 the same as under Rosetta; Default: 133 differ in the last bits. Rosetta takes about 1.8 times the processor time of ARM (issue 6) |
| 2026-12-26 | section 4, steps 4 to 6 | the same, Excel for Mac 16.118.1 | 6d376b280 | Excel for Mac rounds once and has Apple's elementary functions, native and under Rosetta (issue 6) |
| 2026-12-27 | step 4 | Mac with M3 Ultra, macOS 27.3 | 196bb99b8, with changes | 5, 7 and 8. Copying out works. Paste from the ribbon put WebKit's own small Paste button in the way, and pasted the workbook's older copy when that was dismissed; Print opened no print window. Both repaired (`mac/view.rs`, `mac/page.js`): a portrait and a landscape sheet show in the system's print window with their own paper. Nothing was sent to a printer. The window took a new size while a workbook calculated for 40 seconds. Edit, Paste with the mouse pasted nothing in the sheet, and is repaired too (`mac/shell.rs`). Not tried: a menu held open |
| 2026-12-27 | step 5 | Mac with M3 Ultra, macOS 27.3 | 196bb99b8 | Finder's Open With starts the program with the workbook, and opens a second one in a window of its own |
| 2026-12-28 | tests and values, `every-system` | GitHub's machines: M Mac (macOS 15), Intel Mac (macOS 26), Linux and Windows, each on x64 and ARM | 638c58ea5 (values), 9473b9aad (tests) | the same questions on all six: 2.6 million answers of the engine, functions, macros and models, and 38 printed pages; no answer and no page differs. All tests pass on the Intel Mac in run 52246197915; on the M Mac two of three parts so far, because no machine was free for the third |
| 2026-12-28 | the page in Safari | the same Mac with macOS 15 | c5a55689b | The machine has no graphics chip, so Safari waits 15 seconds for each WebGL drawing. With the sheet as a table its cases run (`program.yml`, part `safari`) |
| 2026-12-29 | step 5 | MacBook Pro with M1 Pro (MacBookPro18,1), macOS 27.3, a person at its own trackpad and keyboard | 15435c2b8 for pinch, e04089867 for the rest, each with pull requests that were open then | Scrolling with two fingers works. Pinch to zoom was slow and jerky; with pull request 18 it is quick. Press and hold for an accent works, in an open cell and in one that is only selected. The window works on a second screen, an iPad Pro. The disk images were made on the Mac with M3 Ultra. Not tried: a second screen of scale 1, Japanese and Chinese input, accents in the formula bar |
| 2026-12-30 | step 4 | Mac with M3 Ultra, macOS 27.3 | 588c3093ff, with changes | the process of a window's page was ended by hand: the window stayed blank for good. Now it loads its page again, with the workbook as it was. Tried: a new workbook, a file (then saved), two windows, before the page had connected, twice within 30 seconds (it says so first), and the program ended afterwards (the recovery offers all edits). Whether this was the blank window of 25 December is not known |

The project's own work item is dc-17spk.23. Commit messages of its own people begin with it; yours need not.
