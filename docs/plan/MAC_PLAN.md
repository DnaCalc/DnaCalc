# DNA Calc on the Mac: how to build it, what is missing, in which order

Written 2026-12-24, for a person or an agent who sits at a Mac and knows nothing of this project's history.
Nobody has run DNA Calc on a Mac yet. The code for it was written and checked on Linux.

Read this page from the top. Do the steps in their order, and write what you find under "Results" at the end.

## 1. In short

DNA Calc is a spreadsheet program in Rust that opens, calculates, edits and saves Excel workbooks. Its model is Excel
for **Windows**, on every platform, the Mac included ([why](../design/MACOS_POLICY.md)). Do not imitate Excel for Mac.

There are two programs to bring to the Mac:

| Program | What it is | Mac state |
|---|---|---|
| `dnacalc` (`apps/dnacalc`) | A command line program. `dnacalc serve` also shows the full application in your browser | No window code needed. Never built on a Mac |
| `dna-calc-desktop` (`apps/dna-calc-desktop`) | The application with its own window. Runs on Windows and Linux | A first version of its Mac window is written. It passes the compiler's type check and has never been linked or started |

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

Get the source. DNA Calc is public; it also builds from the repositories `DnaCalc/CalcVBA` and `DnaCalc/CalcForms`
(cargo fetches them). If cargo cannot fetch those two, you need a GitHub account that may read them; set
`CARGO_NET_GIT_FETCH_WITH_CLI=true` so that cargo uses your own git sign-in.

```sh
git clone https://github.com/DnaCalc/dnacalc.git && cd dnacalc
```

[AGENTS.md](../../AGENTS.md) has the rules for working here. The ones you meet first: work on `master`, run
`cargo xtask check` before each push, never run two cargo commands at once in the same clone, product code is in
Rust, and a missing feature gives an honest error and never a pretended result.

## 3. The steps

Each step ends with something you can see. Commit after each one. A first build takes 10 to 20 minutes.

### Step 1: the command line program

```sh
cargo build -p dnacalc
target/debug/dnacalc --help
target/debug/dnacalc diff crates/calc-engine/tests/fixtures/dc_10y/oracle.xlsx
```

`diff` recalculates a workbook that Excel saved and compares each formula with Excel's own value. The same command on
Linux is the reference: the Mac must give the same count of matches and no others.

**Known obstacles**, found by type-checking for `aarch64-apple-darwin` on Linux:

- `calcvba-hal`, in the CalcVBA repository, does not compile for the Mac at the revision DNA Calc uses (7e31251cf): it asks for
  `serde_json` and three pieces of code on Linux only (`crates/calcvba-hal/Cargo.toml` line 41, and
  `src/adapters/standard/process.rs` lines 27, 43 and 69). Adding `target_os = "macos"` in the four places repairs it.
  CalcVBA's master has this since a3dddd5 (2026-12-24). DNA Calc has it as soon as its pinned revision of CalcVBA moves
  past that commit, in DNA Calc and in CalcForms together (`grep -rn CalcVBA.git --include=Cargo.toml .`).
- With that repair every crate of `dnacalc` and of the window program passes the type check.
- `crates/calc-xll-host/src/sys/unix.rs` answers "unknown" on a Mac where Linux reads `/proc` or `dl_iterate_phdr`. That is
  enough for step 1; step 6 fills it in.

### Step 2: the numbers and the tests

```sh
cargo test -p calc-func -p calc-engine -p calc-fml -p calc-doc
cargo test -p dnacalc
```

- **The numbers must match to the last bit.** Excel calculates with Intel's old 80-bit x87 unit. On other processors
  `crates/calc-func/src/ported/excel_numeric/soft87` does this in software, as the browser build already does, so the
  answers should be right. No one has run it on ARM. A difference in the last bit is a real error: look first for a
  function of the system's mathematics library (`f64::sin`, `powf`, `exp`), which Apple computes differently, in place
  of our own.
- A test that asserts what only Linux does fails here for that reason. Give it the Mac's branch
  (`#[cfg(target_os = "macos")]`) with what is right for the Mac. Never switch a test off to get past it.
- `cargo xtask check` must pass at the end. It is written for Windows and Linux; repair what it assumes.

### Step 3: the application in the browser

This shows the whole application on the Mac without our window, so it separates faults of the engine from faults of the
window.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 DNACALC_WEB_PROFILE=dev \
  cargo xtask app bundle classic-preview --out target/page        # 10 to 20 minutes the first time
target/debug/dnacalc serve --assets target/page                   # prints an address; open it in Chrome, then in Safari
```

Safari uses the same engine as our window will. Try the list of step 4 in it.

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
2. **Opening a file from Finder.** Finder does not pass a file as an argument; it sends the event
   `application:openURLs:`. Handle it in `Delegate` in `mac/shell.rs`, give it a handler as `set_close_handler` has, and
   in `apps/dna-calc-desktop/src/app.rs` treat it as `--open`. It can arrive before the page is ready: keep it until then.
3. **The menu bar.** Now: the application menu, Edit, Window. File (New, Open, Save, Save As, Print) is missing; its items should run
   the page's own commands. Do not move the ribbon into it.
4. **Alt and Option.** Excel's Alt key tips clash with Option, which types characters on a Mac. Leave the key tips off
   on a Mac until someone decides otherwise, and see that Option still types.
5. **Trackpad, Retina and dark mode.** Smooth scrolling, pinch, sharp text on a screen of scale 2, and the window moved
   between two screens of different scale.
6. **Input methods.** Japanese or Chinese input in a cell and in the formula bar; press and hold for accents.
7. **Fonts.** Workbooks name Calibri and Aptos, which a Mac lacks unless Office is installed. The page then takes
   fonts of the same widths where we ship them. Compare column widths with Linux.

### Step 6: macros, native libraries and add-ins

Macros in VBA run through the interpreter and should work after step 4. The rest needs work, all of it in places that
say Linux today:

| What | Where | What to do |
|---|---|---|
| `Declare` into native libraries | `crates/calc-vba/src/runtime/spreadsheet.rs`, the three `target_os = "linux"` | Allow the Mac; `foo.dll` in a workbook looks for `libfoo.dylib` |
| Add-ins in C, built for the Mac | `crates/calc-xll-host/src/sys/unix.rs`; the `cfg`s in `apps/dnacalc/src/{application_addins,lib,mounts,cells}.rs` | The Mac has no `dl_iterate_phdr`: list loaded libraries with `_dyld_image_count` and `_dyld_get_image_name`, stack limits with `pthread_get_stackaddr_np` |
| COM objects inside the process | `crates/calc-com-host/src/sysv.rs` (Intel's calling convention only) | Write the ARM one, or leave it refused; no add-in needs it yet |
| VBA's compiler to machine code (JIT) | `calcvba-jit/src/native.rs` in the CalcVBA repository: three places take "System V" to mean "not Windows" | Apple's ARM convention is neither. DNA Calc uses the interpreter, so this is only about speed. The memory must come from `mmap` with `MAP_JIT` in a signed program |
| Office Add-ins, and all add-in managing | A thread of its own works on this for Linux | Take over what it did; Linux and Mac follow one rule |

Windows' own `.xll` and `.dll` files, COM add-ins and RTD servers never run on a Mac. They are refused with a message.

### Step 7: package and sign

Nothing is written for this yet. `deploy/linux/package-desktop.sh` is the model: it builds the page block and the
program, collects the licences and packs them. Make `deploy/mac/package.sh` that builds:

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

**With one.** Signing and publishing are the owner's steps, never an agent's:

```sh
codesign --force --options runtime --timestamp --entitlements deploy/mac/entitlements.plist \
  --sign "Developer ID Application: ..." "DNA Calc.app"
xcrun notarytool submit DNA-Calc-<version>-macos-arm64.dmg --keychain-profile dnacalc --wait
xcrun stapler staple DNA-Calc-<version>-macos-arm64.dmg
spctl --assess --type execute --verbose "DNA Calc.app"
```

The entitlements are `com.apple.security.cs.allow-jit` and, so that people's own add-ins can load,
`com.apple.security.cs.disable-library-validation`. Leave both out until step 6 needs them: Apple's gatekeeper looks
harder at a program that has the second. Read Apple's current page on notarization before the first try; these commands were written
without a Mac.

Done when the `.dmg` from a download opens on a Mac that has never seen DNA Calc, installs by dragging, and opens a
workbook with a double-click.

## 4. What the owner must decide or supply

1. Who has the Mac, and whether an agent may use its screen.
2. The Apple Developer Program membership (a yearly fee) and the name on it. Only for giving the program to others.
3. Publishing. Nothing goes on a website, a release page or Homebrew without the owner's yes.

Already decided ([MACOS_POLICY.md](../design/MACOS_POLICY.md), section 7): the Mac behaves as Excel for Windows; Apple
silicon only; a download and not the App Store; code allowed on Linux is allowed on the Mac.

## 5. If you have no Mac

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

## 6. Results

Add a line for each step you did: date, macOS version, Mac model, commit, what you saw.

| Date | Step | Machine | Commit | Result |
|---|---|---|---|---|
| 2026-12-24 | type check (section 5) | Linux | see history | `dna-calc-desktop` with its window and `dnacalc` with its tests pass, with the repair of `calcvba-hal` above |

The tracker's work item is dc-17spk.23; begin commit messages with it.
