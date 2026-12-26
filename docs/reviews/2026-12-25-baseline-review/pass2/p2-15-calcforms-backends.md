# Pass 2 Deep Correctness & Systems Audit — Slice P2-15 (CalcForms Binary/Codegen & Platform Backends)

**Audit Date:** 2026-12-25  
**Target Commit:** `CalcForms` HEAD `cd7c5016` (cross-checked against `DnaCalc` HEAD `b05b5053` and `CalcVBA` HEAD `23401755`)  
**Audited Files:**
- `CalcForms/crates/calcforms-calcvba-adapter/` (`build.rs`, `src/designer.rs`, `src/office.rs`, `src/sheet.rs`, `src/library.rs`, `src/extra.rs`)
- `CalcForms/crates/calcforms-pal-win/src/` (`lib.rs`, `text.rs`, `raster.rs`, `window.rs`, `input.rs`, `clipboard.rs`)
- `CalcForms/crates/calcforms-pal-web/src/lib.rs`
- `CalcForms/crates/calcforms-bootstrap/src/` (`lib.rs`, `input.rs`, `main.rs`, `bin/calcforms-workbook.rs`)
- `CalcForms/crates/calcforms-headless-runner/src/lib.rs`

**Unsafe Code Verification Note:** Direct `rg -n "unsafe"` verification confirms **zero `unsafe` blocks** exist anywhere in `calcforms-pal-win` or the other four audited crates. All five crates enforce `unsafe_code = "forbid"` in `Cargo.toml` and `#![forbid(unsafe_code)]` in crate roots (`calcforms-pal-win/src/lib.rs:25`, `calcforms-calcvba-adapter/src/lib.rs:10`, `calcforms-bootstrap/src/{lib,main,bin/calcforms-workbook}.rs`). Native FFI/COM/Win32 `unsafe` code is delegated to dependencies (`dwrote`, `clipboard-win`, `winit`, `softbuffer`, `tiny-skia`, `web-sys`) and to host-side `DnaCalc/crates/calc-form-pane`.

---

## Findings Summary

| Severity | Count | Findings |
|---|---:|---|
| **CRITICAL** | 0 | — |
| **HIGH** | 5 | P2-15-01, P2-15-02, P2-15-03, P2-15-04, P2-15-05 |
| **MEDIUM** | 4 | P2-15-06, P2-15-07, P2-15-08, P2-15-09 |
| **LOW** | 2 | P2-15-10, P2-15-11 |
| **Total** | **11** | |

---

## Detailed Findings

### P2-15-01: [HIGH] Exponential Storage Traversal DoS in `designer::names`, Unbounded MultiPage `pages` OOM, and 32-bit `usize` Overflow in `page_ids` (`CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs:425-447, 1275-1278, 1318-1334`)

- **Failure Mechanism:**
  1. **Exponential CPU/memory DoS in `designer::names()`:** Whenever `designer::read()` rejects a malformed UserForm storage, `DnaCalc`'s `FormDesign::read()` (`DnaCalc/crates/calc-vba/src/calcforms.rs:155-159`) automatically falls back to `office::saved_names(project, at)` (`designer::names`). Unlike `container()`, `names()` enforces **no total control/name cap** and **no visited-storage or `site.id` deduplication**. Because `form_control()` (`designer.rs:1088-1103`) allows duplicate `site.id` values within the same `f` stream, a tiny crafted CFB storage (<300 KB) containing 9 nested storages (`/`, `/i1`, `/i1/i1`, ..., up to `MAX_DEPTH = 8`) where each `f` stream lists `k` sites (up to `MAX_CONTROLS = 2048`) all pointing to `site.id = Some(1)` causes the `while let Some((path, depth)) = storages.pop()` loop to traverse up to $k^8$ (`2048^8 = 2^88`) entries, hanging the host thread indefinitely and exhausting RAM via `names.push(site.name)`.
  2. **Multi-GB OOM amplification in `container()` via uncapped `MultiPage` pages:** At `designer.rs:1275-1278`, for every `MultiPage` control, `container()` allocates `controls[index].pages = vec![PersistedPage::default(); count]` where `count = page_ids(&stream(storage, &nested.join("x"))?)?.len()`. Neither `page_ids()` nor `container()` caps `count` against `MAX_CONTROLS`, and duplicate `site.id`s are not rejected. A crafted `.frx`/`.xlsm` with 2,048 `MultiPage` sites in `/f` all referencing the same `/i1` storage whose 4 MiB `x` stream contains 349,524 minimal 8-byte `PageProperties` records + 4-byte page IDs (~12 bytes/page, within `MAX_STREAM = 4 MiB`) allocates `2,048 × 349,524 × sizeof(PersistedPage) (~96 B) ≈ 68.7 GB` before `read()` ever reaches line 375 to reject empty page names. (Similarly, `TabStrip` `Texts` fields at `designer.rs:1484-1491` have no cap on `control.pages.len()`.)
  3. **32-bit `usize` overflow in `page_ids()` on `wasm32`:** `calcforms-calcvba-adapter` is compiled for `wasm32-unknown-unknown` in `DnaCalc` and browser experiments. At `designer.rs:1326-1327`, `let count = record.packed(4)? as usize; if count + 1 == records` overflows `usize` on 32-bit targets when a crafted `x` stream has `mask & 2 != 0` and `count == 0xFFFF_FFFF` (`u32::MAX`): panicking with arithmetic overflow in debug builds and wrapping to `0 == records` on the first record (`records == 0`) in release builds.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs:425-447` (`names`), `1146-1161` (`child`), `1275-1278` (`container`), `1318-1334` (`page_ids`), `1483-1491` (`embedded` TabStrip).
  - Caller: `DnaCalc/crates/calc-vba/src/calcforms.rs:155-159` (`FormDesign::read`).

- **Minimal Fix:**
  - In `names()`, cap total collected names at `MAX_CONTROLS` and track visited storage paths (or `BTreeSet<PathBuf>`) so each nested storage is traversed at most once.
  - In `container()`, track seen `site.id`s per container and reject duplicates, and track a cumulative budget for controls + pages + tabs bounded by `MAX_CONTROLS`.
  - In `page_ids()`, check `count <= MAX_CONTROLS` and replace `count + 1 == records` with `count.checked_add(1) == Some(records)`.

---

### P2-15-02: [HIGH] VBA Source Code Injection via Unvalidated Identifiers/Values & Multi-Pass Template Placeholder Corruption (`CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:249, 272-427, 452-533, 717-755, 896` & `sheet.rs:328-397`)

- **Failure Mechanism:**
  1. **Unvalidated module/control/page identifiers and raw VBA expressions interpolated into generated code:**
     - When `DnaCalc` loads an untrusted `.xlsm`, `calcvba_office::Project::validate` (`CalcVBA/crates/calcvba-office/src/lib.rs:536-567`) only forbids control characters and `/\:!"<>|?*` in `module.name` — it **permits spaces, `'`, `()`, `.`, `,`, `=`, `&`, `+`, `-`, and VBA keywords**.
     - `DnaCalc/crates/calc-vba/src/calcforms.rs:181-206` (`compose`) and `DnaCalc/crates/calc-host-vba/src/lib.rs:1211, 1233` pass untrusted workbook `module.name` and `design.module` directly into `WorkbookForm::module_and_generated_lines`, `office::support_modules`, and `sheet::sheet_controls_module`.
     - None of `WorkbookForm::module_and_generated_lines` (`office.rs:272, 409`), `WorkbookForm::projects` (`office.rs:249`), `WorkbookForm::build_controls` (`office.rs:453, 458-462, 475, 481-490`), `support_modules` (`office.rs:747`), or `sheet_controls_module` (`sheet.rs:367-379`) validate identifiers with `office::valid_name()`. Consequently, crafted form or sheet names interpolate raw VBA tokens directly into `Set Lifecycle = %FORM_NAME%` / `Set %FORM_NAME% = Nothing` (`WorkbookFormLifetime.vba:583,585`), `Set NewForm = New {form}` (`office.rs:747`), `DefaultForm() As {self.name}` (`office.rs:249`), and `{module}.CalcFormsHostBuildControls` (`sheet.rs:367-379`).
     - Additionally, `WorkbookForm::build_controls` and `control_state` interpolate public fields `control.value` unquoted at `office.rs:515` (`MultiPage`/`TabStrip`) and `office.rs:896` (`ScrollBar`/`SpinButton`), and interpolate `self.properties`, `control.properties`, `page.properties`, and `tab.properties` verbatim as `{obj}.{property} = {value}` (`office.rs:308, 466, 490, 504`), and interpolate `f64` geometry/font sizes (`office.rs:299, 767-774, 788`) without `.is_finite()` checks (emitting invalid `NaN`/`inf` identifiers). Any programmatic caller populating `WorkbookForm`/`SheetControls` from untrusted inputs gets direct multi-statement VBA injection (e.g., `value = "0: Shell \"calc\""`).
  2. **Multi-pass `.replace()` template injection / corruption from untrusted form/control text:**
     - `WorkbookForm::module_and_generated_lines` (`office.rs:365-409`) substitutes `%BUILD%` with `&build` (containing all user-controlled `Caption`, `Text`/`Value`, `Tag`, `ControlTipText`, `Font.Name`, `RowSource`, `ControlSource`) at line 374, and **afterwards** runs `.replace("%INITIALIZE%", ...)`, `.replace("%ACTIVATE%", ...)`, `.replace("%DEACTIVATE%", ...)`, `.replace("%TERMINATE%", ...)`, `.replace("%QUERY_CLOSE%", ...)`, `.replace("%RESIZE%", ...)`, `.replace("%INPUT%", ...)`, and `.replace("%FORM_NAME%", ...)` across the entire `host` string (lines 378-409).
     - Any `.xlsm`/`.frm`/`.frx` UserForm or control whose `Caption`, `Text`, `Tag`, or `ControlTipText` contains `%ACTIVATE%` or `%DEACTIVATE%` has multi-line VBA (`    If CalcFormsHostActive Then Exit Sub\n    CalcFormsHostActive = True\n`) spliced into the middle of its string literal in `CalcFormsHostBuild`, causing an unterminated-string VBA syntax error that breaks form compilation. Occurrences of `%FORM_NAME%`, `%INPUT%`, `%INITIALIZE%`, `%TERMINATE%`, `%QUERY_CLOSE%`, or `%RESIZE%` silently corrupt the displayed caption/value at compile time.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:249, 299, 308, 365-409, 452-516, 742-755, 767-788, 895-897`
  - `CalcForms/crates/calcforms-calcvba-adapter/src/sheet.rs:328-397`
  - `CalcForms/vba/calcforms/runtime/WorkbookFormLifetime.vba:437, 583, 585`
  - `CalcVBA/crates/calcvba-office/src/lib.rs:556-567`

- **Minimal Fix:**
  - Validate `self.name`, every `control.name`, and every `MultiPage` `page.name` with `valid_name()` inside `module_and_generated_lines()` and `build_controls()`, and validate form/sheet module names in `support_modules()` / `sheet_controls_module()` (skipping/rejecting non-identifier names; ideally returning `Result`).
  - Parse `control.value` as `i32` before unquoted interpolation at `office.rs:515, 896`, check `.is_finite()` on all emitted floats (`width`, `height`, `left`, `top`, `font_size`), and validate property names/values or replace raw expression strings with a typed `PropertyValue` enum.
  - Perform all fixed template substitutions (`%INITIALIZE%`..`%RESIZE%`, `%INPUT%`, `%FORM_NAME%`) **before** replacing `%BUILD%` (or perform a single-pass template render so user text in `&build` is never re-scanned for placeholders).

---

### P2-15-03: [HIGH] Release-Mode `assert_eq!` Panic in `GdiClassicShaper` (and Debug Panic in `AbGlyphShaper`) on Any Non-Default `FontId` (`CalcForms/crates/calcforms-pal-win/src/text.rs:431-434, 132-136`)

- **Failure Mechanism:**
  - `GdiClassicShaper::shape_with_font_rounding` (`text.rs:431-434`) executes an unconditional release-mode `assert_eq!(key.font, self.font_id, "requested face differs from loaded face")`. `AbGlyphShaper::shape` (`text.rs:132-136`) executes the same check via `debug_assert_eq!`.
  - Both `calcforms-workbook` (`calcforms-bootstrap/src/bin/calcforms-workbook.rs:35-36`, using `load_desktop_text(FontId(1), ...)`) and `calcforms-bootstrap/src/main.rs:406` register a single shaper bound to `FontId(1)`.
  - In VBA, whenever **any** control on a UserForm has `Bold`, `Italic`, `Underline`, `Strikethrough`, or a font name other than `"Tahoma"`, `OxControlCore.cls:804-806` + `UserForm.cls:437` invokes `Surface.FontId(mFontName, mFontStyle)` → `FontFace::id(...)` (`calcforms-pal/src/scene.rs:214-228`), which returns `FontId(>= 2)`, and passes it to `Surface.MeasureBatch` (`surface.rs:414, 424`). Untrusted VBA can also pass any arbitrary `FontId` directly via `Surface.MeasureText(99, 8250, "x")`.
  - Calling `shape` / `shape_with_font_rounding` with any `FontId != FontId(1)` **immediately panics and terminates the Windows host process in release builds** (and panics in debug builds on all platforms via `AbGlyphShaper`), violating the single-face fallback already implemented in `SceneTextResolver::font` (`text.rs:88-89`).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal-win/src/text.rs:87-90` (`SceneTextResolver::font`), `129-136` (`AbGlyphShaper::shape`), `425-434` (`GdiClassicShaper::shape_with_font_rounding`).
  - Trigger chain: `CalcForms/vba/calcforms/OxControlCore.cls:804-806` → `UserForm.cls:437` → `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:361, 369, 414, 424` → `text.rs:431`.

- **Minimal Fix:**
  - Remove the `assert_eq!` at `text.rs:431` and `debug_assert_eq!` at `text.rs:132` (matching `SceneTextResolver::font`'s documented single-face fallback), or evolve the shaper to resolve `FontFace::of(key.font)` against a cached face map with fallback to the default loaded face.

---

### P2-15-04: [HIGH] `.expect()` Panic on >16M-Pixel Glyph Masks, Signed Integer Overflow, Unclamped Underline DoS Loop, and DirectWrite Per-Call Resource Churn (`CalcForms/crates/calcforms-pal-win/src/raster.rs:624-638, 675-680, 706-713` & `text.rs:214-314, 448-465`)

- **Failure Mechanism:**
  1. **Unconditional `.expect()` crash on oversized or failing glyph masks (`raster.rs:634`):** `gdi_glyph_mask()` (`text.rs:256-258`) returns `Err("glyph mask exceeds the raster allocation limit")` whenever the unclipped bounding box of a `TextRun` exceeds `16_777_216` pixels (triggered by a long text string, large `Font.Size`, or large glyph positions in a `ScenePatch` — even when clipped inside a small TextBox because `gdi_glyph_mask` does not clip to the viewport/clip rect). `SkiaSink::draw_text` (`raster.rs:634`) calls `.expect("rasterize retained Windows glyph run")`, panicking the entire Windows desktop process.
  2. **Signed `i32` overflow/underflow in `gdi_glyph_mask` (`text.rs:252-255`) and outline draw (`raster.rs:676-677`):**
     - If any glyph position or origin is `NaN`, `left` stays `f32::INFINITY` (`as i32 == i32::MAX`) and `right` stays `f32::NEG_INFINITY` (`as i32 == i32::MIN`); then `right.ceil() as i32 - left + 3` (`text.rs:254`) overflows `i32` (panicking in debug builds, wrapping to arbitrary dimensions in release). Likewise, extreme negative coordinates (`<= i32::MIN + 2`) underflow `left.floor() as i32 - 3` (`text.rs:252`).
     - In `raster.rs:676-677`, `let px = ox as i32 + px_off as i32` overflows `i32` when `ox` saturates to `i32::MAX` from a large coordinate in a `ScenePatch` (same risk in `mask.left + (index % mask.width) as i32` at `raster.rs:643-644`).
  3. **Unclamped accelerator underline loop DoS (`raster.rs:706-713`):** `for px in (x0.round() as i32)..(x1.round() as i32)` is never clamped to the visible clip/surface interval `[cl.max(0), cr.min(surf_w)]`. A `DrawText` primitive with `underline_accelerator: true` and large advance or scale iterates up to `i32::MAX` (~2.1 billion) times calling `blend_pixel` on off-screen coordinates, freezing the UI thread.
  4. **DirectWrite `.expect()` panics & severe per-call COM/heap churn (`text.rs:214-307, 448-465`):**
     - `GdiClassicShaper::shape_with_font_rounding` (`text.rs:448-465`) `.expect()`s on `FontFile::new_from_buffer`, `create_face`, `gdi_compatible_glyph_metrics` (reachable with extreme `em_px` from untrusted `size_milli_pt = u32::MAX`), and `self.font.units_per_em()` (which `load_desktop_text` never validated at `text.rs:374`).
     - On **every single `DrawText` call of every frame**, `gdi_glyph_mask` (`text.rs:214-307`) copies the entire TTF font file onto the heap (`font.font_data().to_vec()`, ~800 KB for `tahoma.ttf`), creates a new DirectWrite `FontFile`, `FontFace`, `GdiInterop`, OS GDI `BitmapRenderTarget` (HDC + HBITMAP), and `RenderingParams`, and invokes `get_opaque_values_as_mask()` **twice** (lines 262 and 303 — allocating an entire second RGBA `Vec<u8>` solely to verify alpha == 0).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal-win/src/raster.rs:624-683, 706-713` (`SkiaSink::draw_text`)
  - `CalcForms/crates/calcforms-pal-win/src/text.rs:207-314` (`gdi_glyph_mask`), `362-398` (`load_desktop_text`), `425-465` (`GdiClassicShaper::shape_with_font_rounding`)

- **Minimal Fix:**
  - Pass the device clip box `(cl, ct, cr, cb)` intersected with `(0, 0, surf_w, surf_h)` into `gdi_glyph_mask`, compute bounds in `i64` after rejecting non-finite coordinates, and in `raster.rs:634` handle `Err` gracefully (fall back to the outline rasterizer or skip the run) instead of `.expect()`.
  - Clamp the underline range at `raster.rs:708` to `(x0.round() as i32).max(cl).max(0)..(x1.round() as i32).min(cr).min(surf_w)` and use `checked_add` at `raster.rs:643-644, 676-677`.
  - Validate `font.units_per_em().is_some()` in `load_desktop_text`, cap `em_px` to a safe finite range, return fallback metrics if `gdi_compatible_glyph_metrics` fails, cache thread-local DirectWrite `FontFace`/`GdiInterop`/`RenderingParams`, and remove the redundant first `get_opaque_values_as_mask()` call.

---

### P2-15-05: [HIGH] Unchecked `controls[parent].pages[page]` Indexing Panics in `office.rs` & Intra-MultiPage Duplicate Name Bypass in `designer.rs` (`CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:456-460` & `designer.rs:360-379, 1193-1212`)

- **Failure Mechanism:**
  1. **Unchecked slice indexing panic (`office.rs:456-460`):** `WorkbookForm::build_controls` indexes `&self.controls[parent].name` and `&self.controls[parent].pages[page].name` directly without bounds checking. Because `WorkbookForm.controls`, `PersistedControl.parent`, `PersistedControl.page`, and `PersistedControl.pages` are all `pub` fields (and `SheetControls::members()` calls `form.build_controls` directly at `sheet.rs:340`), any out-of-range `parent` or `page` index panics instead of returning `Err`. Moreover, `build_controls` does not check `parent < current_index` or that `self.controls[parent].kind` is actually `Frame`/`MultiPage`, allowing forward/self-parent references that fail at runtime with `Nothing.Controls`.
  2. **Intra-MultiPage duplicate names & duplicate page IDs bypass `designer::read` (`designer.rs:360-379, 1193-1212`):** In `designer::read`, the duplicate-name check only scans `controls[at + 1..]`. It never checks whether:
     - two `PersistedPage`s belonging to the **same** `MultiPage` share a name (e.g., `Page1` and `Page1`), or
     - a `MultiPage`'s own `control.name` collides with one of its own `pages[i].name`.
     Additionally, in `container()` (`designer.rs:1193-1212`), if two `site.class == 7` sites carry the same `site.id`, the second silently overwrites `controls[*parent].pages[page].name` and `picture` and appends duplicate properties. Crafted `.frx`/`.xlsm` forms with duplicate intra-MultiPage names pass `designer::read` and generate duplicate `Public` member declarations in `office.rs:453, 481`, breaking VBA compilation.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:445-460` (`WorkbookForm::build_controls`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs:360-379` (`read`), `1193-1212` (`container`)

- **Minimal Fix:**
  - In `office.rs:445-460`, enumerate `(idx, control)` and replace direct indexing with `self.controls.get(parent)` (requiring `parent < idx` and matching `Frame | MultiPage`) and `.pages.get(page)`, returning `Err(...)` on violation.
  - In `designer.rs:360-379`, insert each lowercased control and MultiPage page name into a single `BTreeSet<String>` and fail if `!seen.insert(name.to_ascii_lowercase())`; in `container()`, reject a `site.class == 7` whose target `page` was already populated.

---

### P2-15-06: [MEDIUM] Heuristic VBA Declaration/Procedure Splitter & Event-Handler Scanner Miscompile Valid Forms (`CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:285-297, 316-325`)

- **Failure Mechanism:**
  1. **Declaration/procedure split misfires (`office.rs:285-295`):** `module_and_generated_lines` finds the split point by scanning whether either of the first two whitespace-separated tokens is `"Sub"`, `"Function"`, or `"Property"`. This breaks valid VBA UserForm code in three concrete ways:
     - **Comments before declarations:** `' Sub helpers` yields tokens `["'", "Sub", ...]` → matches `"Sub"` at index 1, splitting *before* subsequent module-level `Dim`/`Private` variables and placing them after 600 lines of generated procedures (VBA compile error).
     - **`Declare Sub` / `Declare Function` in declarations:** `Declare Sub Sleep Lib "kernel32" (ByVal ms As Long)` has `"Sub"` at index 1 → splits before the `Declare` and subsequent variables (VBA compile error).
     - **`Private Static Sub` / `Public Static Function` / `Friend Static Property`:** `"Sub"`/`"Function"`/`"Property"` is at token index 2, past `.take(2)` → skipped, inserting `Implements ICalcFormsLifecycle` and `Public WithEvents` *after* the first procedure (VBA compile error) and leaving any `UserForm_*` handler inside `declarations` instead of `procedures`, silently disconnecting the event.
  2. **False-positive event wiring (`office.rs:316-325`):** `handled(event)` returns `true` if **any** whitespace token on any line of `procedures` (including comments, string literals, or identifiers before `(`) matches `UserForm_<event>`. A comment such as `' UserForm_Initialize is unused` causes `office.rs:392` to emit a call to nonexistent `UserForm_Initialize`, breaking compilation with "Sub or Function not defined".

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:285-297, 316-325, 359-400`

- **Minimal Fix:**
  - Ignore blank/comment lines (`'` or `Rem`) and `Declare` statements, skip all leading scope/modifier keywords (`Public`, `Private`, `Friend`, `Static`) before matching `Sub | Function | Property` (matching `build.rs:66-72` and `calc-vba/src/calcforms.rs:290-293`), and restrict `handled(event)` to actual `Sub UserForm_<event>` procedure headers.

---

### P2-15-07: [MEDIUM] Web PAL Panics, $O(n^2)$ `measure_text` Browser Freeze, Zero-Scale `inf` Corruption, and Silent Visual Drops (`CalcForms/crates/calcforms-pal-web/src/lib.rs:12-63, 82-89, 149-154, 210-241, 270-282`)

- **Failure Mechanism:**
  1. **WASM panics & global thread-local canvas overwrite (`lib.rs:12-25, 35, 47`):** `CanvasShaper` stores the `CanvasRenderingContext2d` in a single `thread_local! static CANVAS`, so creating a second `CanvasShaper::new(canvas2)` silently clobbers all earlier instances. `CanvasShaper::shape()` panics on `canvas.as_ref().expect("a canvas before the first text")` (line 35) if called uninitialized/cross-thread, and panics on `canvas.measure_text("Hg").expect("text metrics")` (line 47) if the browser throws on a lost/detached canvas context (inconsistent with lines 39-40, which handle `measure_text` fallibly). Furthermore, if `font_bounding_box_ascent()`/`descent()` returns `NaN`, line 234 propagates `NaN` into `fill_text` coordinates.
  2. **$O(n^2)$ WASM→JS string-measurement DoS (`lib.rs:42-46`):** For an $n$-character string, `shape()` invokes `canvas.measure_text(&text[..at + letter.len_utf8()])` for every character index, marshaling and shaping $\frac{n(n+1)}{2}$ characters across the WASM-JS boundary on a single `MeasureText` call (e.g., 50M characters for a 10,000-char TextBox value), freezing the browser UI thread.
  3. **Division-by-zero / non-finite `scale` (`lib.rs:270-282`):** `paint(canvas, scene, scale)` computes `pixel: 1.0 / scale` without validating `scale.is_finite() && scale > 0.0`. If `scale == 0.0` (e.g., hidden/collapsed `0×0` canvas), `pixel` becomes `f64::INFINITY`, producing `NaN`/`inf` geometry in `StrokeRect` (`lib.rs:157-163`), `DrawEdge` (`lib.rs:249-250`), and `set_line_width(inf)` (`lib.rs:105`).
  4. **Silent rendering omissions & state bleed (`lib.rs:85-87, 149-154, 210-241`):**
     - `Prim::DrawImage { .. } => {}` (line 241) silently drops every image primitive without placeholder or diagnostic (contradicting the visible-renderer contract tested at `calcforms-pal-win/src/raster.rs:1594`).
     - `Prim::Gradient` (lines 149-154) and `Paint::LinearGradient` (lines 85-87) collapse all gradients to stop 0; if `stops` is empty, `""` is passed to `set_fill_style_str`, which per HTML5 Canvas2D spec is ignored — silently bleeding the previous primitive's fill color!
     - `Prim::DrawText` (lines 210-240) ignores `flags.underline_accelerator` and `FontFace::of(run.key.font)` (always drawing regular `Tahoma`).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal-web/src/lib.rs:12-64, 82-89, 149-165, 210-264, 270-282`

- **Minimal Fix:**
  - Guard `paint()` with `if !scale.is_finite() || scale <= 0.0 { return; }`.
  - Replace `.expect()` at lines 35 and 47 with fallible fallback metrics (using `StubShaper`-equivalent heuristics and finite defaults if `font_bounding_box_{ascent,descent}` is non-finite).
  - Replace the $O(n^2)$ prefix loop with per-character advance accumulation (or batched JS measurement / single-pass character width cache) so measurement scales $O(n)$.
  - Render a visible placeholder or decoded bitmap for `Prim::DrawImage`, skip empty-stop gradients rather than passing `""` to `set_fill_style_str`, implement `create_linear_gradient`, and apply `FontFace::of(run.key.font)` + `flags.underline_accelerator`.

---

### P2-15-08: [MEDIUM] `calcforms-bootstrap` Pointer-Scale Division-by-Zero / `f64::EPSILON` Blowup, Unrepainted `Activate`/`Deactivate`, and Error Overwrite (`CalcForms/crates/calcforms-bootstrap/src/lib.rs:72-76, 94-113, 143-155`)

- **Failure Mechanism:**
  1. **Zero-surface division & minimized-window `f64::EPSILON` coordinate blowup (`lib.rs:72-75, 108-110`):** Unlike `main.rs:215-216, 254`, `run_form_window` does not clamp `scene.surface.width`/`height` with `.max(1)`. If a scene has a zero dimension, `window_size.0 / 0.0` yields `f64::INFINITY`, collapsing every mouse hit in `input::logical_point` (`input.rs:120`) to `(0, 0)`. Even for normal scenes, when the window is minimized (`window_size = (0.0, 0.0)`), `.max(f64::EPSILON)` sets `scale = 2.22e-16` instead of `1.0`, turning any non-zero pixel coordinate into `i32::MAX` (`2_147_483_647`) when dispatched to VBA.
  2. **`Activate`/`Deactivate` neither emitted by `calcforms-pal-win` nor repainted (`lib.rs:94-99`):** `calcforms-pal-win/src/window.rs:483-486` emits `UiEventKind::FocusIn`/`FocusOut`, never `Activate`/`Deactivate`. Even when `Activate`/`Deactivate` are delivered, `lib.rs:94-99` runs `runtime.perform("PerformActivate"|"PerformDeactivate")?` and then falls through to `input::dispatch_event`, which returns `Ok(None)` → `WindowSignal::Ignore` — never checking `form_window_state()` (so `Unload`/`Hide` in `UserForm_Activate` is ignored) and never re-rendering/repainting changes made by the handler.
  3. **Root-cause callback error overwritten (`lib.rs:145-154`):** If `turn()` returns `Err(err1)` and signals `WindowSignal::Close`, any subsequent queued winit event before exit that also fails overwrites `*callback_failure.borrow_mut()` with `Some(err2)`. Additionally, if `run_scene_window` itself returns `Err`, the `?` at line 151 discards any stored runtime error.

- **Code Reference:**
  - `CalcForms/crates/calcforms-bootstrap/src/lib.rs:72-155` (`run_form_window`)
  - `CalcForms/crates/calcforms-bootstrap/src/input.rs:115-124` (`logical_point`)
  - `CalcForms/crates/calcforms-pal-win/src/window.rs:483-486` (`WindowEvent::Focused`)

- **Minimal Fix:**
  - Clamp `width` and `height` with `.max(1)` and compute `let scale = (window_size.0 / width).min(window_size.1 / height); let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };`.
  - After `PerformActivate`/`PerformDeactivate`, check `runtime.form_window_state()?`, re-render, refresh `*scene`, and return `WindowSignal::Redraw` (and handle `FocusIn`/`FocusOut` consistently).
  - Short-circuit the callback with `WindowSignal::Close` if `callback_failure.borrow().is_some()`, and use `get_or_insert(error)`.

---

### P2-15-09: [MEDIUM] `designer::rewritten` Writes Unreadable MS-OFORMS Records on Invalid Font/Place Inputs & Unescaped Font Names in `SheetState` (`CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs:1627-1638, 1713-1742` & `sheet.rs:120-132, 156-172`)

- **Failure Mechanism:**
  1. **Corrupt `TextProps` written by `set_font` (`designer.rs:1713-1738`):** `set_font` writes `(size * 20.0).round() as u32` without checking `size.is_finite()` or `1..=4_294_967` — the exact range `text_props()` enforces on read (`designer.rs:893`). Persisting a zero, negative, `NaN`, or `>214,748.35 pt` font writes a binary record that `read_control`/`designer::read` subsequently refuses with `"invalid persisted font height"`. Additionally, `effects` is not masked with `& 15` (`saved & !15 | effects`), allowing `effects >= 16` to corrupt unrelated `dwEffects` bits.
  2. **Corrupt negative sizes & loose `Place` parsing (`designer.rs:1627-1638`):** `"Place"` uses `value.split(' ').flat_map(str::parse)` (silently dropping malformed tokens instead of rejecting them) and passes `width`/`height` to `himetric()` without requiring finite non-negative values; negative dimensions are written into the record and then rejected on read-back by `Record::size()` (`designer.rs:866`).
  3. **Unescaped `Font.Name` in `SheetState` wire format (`SheetControls.vba:102` vs `sheet.rs:120-132`):** `CalcFormsHostFont` concatenates `Font.Name` raw without escaping `\`, `\t`, `\r`, `\n`, or `\f`, while `SheetState::read` splits on `\u{c}`, `\n`, `\t` and unconditionally runs `unescape()` (`sheet.rs:127`) on every property value. Any `\` in a font name is corrupted by `unescape()`, and `\t`/`\n`/`\f` desynchronizes `first.lines().zip(now.lines())` (`sheet.rs:131`).

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs:864-871, 889-895, 1627-1638, 1713-1742`
  - `CalcForms/crates/calcforms-calcvba-adapter/src/sheet.rs:118-133, 156-172`
  - `CalcForms/vba/calcforms/runtime/SheetControls.vba:98-104`

- **Minimal Fix:**
  - In `set_font`, reject `!size.is_finite()` or `!(1..=4_294_967).contains(&twips)` and mask `effects & 15`.
  - In `rewritten` `"Place"`, require all 4 space-separated tokens to parse as finite `f64` with `width >= 0.0 && height >= 0.0`.
  - Escape `Font.Name` in `CalcFormsHostFont` with the same `\`/`\t`/`\r`/`\n`/`\f` escaper used by `CalcFormsHostMember`.

---

### P2-15-10: [LOW] `window.rs` Unchecked `buffer[span]` Damage-Slice Indexing & `headless-runner` Silent Type/Error Swallowing and Action Loss on `drain` (`CalcForms/crates/calcforms-pal-win/src/window.rs:321-329` & `calcforms-headless-runner/src/lib.rs:383-397, 423-433, 459-462`)

- **Failure Mechanism:**
  1. **`window.rs` unchecked damage slice (`window.rs:321-329`):** While the `.unwrap()`/`.expect()` calls at `window.rs:259, 273, 299` are strictly guarded by preceding `is_none()`/`matches!(Some(_))` checks (so they are not reachable panics today), `PresentPlan::Damaged` indexes `buffer[span.clone()]` directly at line 323 under the assumption that `softbuffer::Buffer::len() == width_px * height_px` (whereas `PresentPlan::Full` at line 339 uses `.zip()`, which never panics on a truncated/mismatched backend buffer). If any `softbuffer` platform backend returns a buffer shorter than `width * height` after `resize()`, `PresentPlan::Damaged` panics instead of falling back to `PresentPlan::Full`.
  2. **`calcforms-headless-runner` silent error/type swallowing & queue loss (`lib.rs:383-397, 423-433, 459-462`):**
     - `invoke_string` / `read_string` (`lib.rs:423-433`) silently maps non-`BSTR` Variants (including `Variant::Error`, `Variant::Null`, or numeric values) to `Ok(String::new())`, unlike `read_i32`/`read_bool` (`lib.rs:439-449`) which return `Err`.
     - `try_read_accessibility_snapshot` (`lib.rs:459-462`) swallows all VBA runtime errors as `""` in `TraceRow.accessibility_snapshot`.
     - `drain()` (`lib.rs:392`) drains all `0..limit` items out of `script` before dispatching them, silently dropping all remaining queued actions if an early action returns `Err`.

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal-win/src/window.rs:256-259, 272-273, 299, 314-343`
  - `CalcForms/crates/calcforms-headless-runner/src/lib.rs:383-397, 423-462`

- **Minimal Fix:**
  - In `window.rs`, replace `self.surface.as_mut().unwrap()` with `let Some(surface) = self.surface.as_mut() else { return; };` and guard `PresentPlan::Damaged` with `buffer.len() >= width_px * height.get() as usize` (falling back to `PresentPlan::Full` otherwise) or `.get_mut(span)`.
  - In `headless-runner`, return `Err` on non-`BSTR` values in `invoke_string`, pop actions one-by-one in `drain()` (or remove only dispatched actions), and record accessibility-read errors explicitly rather than silently substituting `""`.

---

### P2-15-11: [LOW] `build.rs` Directory-Only `rerun-if-changed` Can Embed Stale `library.image` / `extra.image` Bytecode (`CalcForms/crates/calcforms-calcvba-adapter/build.rs:11-12`)

- **Failure Mechanism:**
  - `build.rs:11-12` emits `cargo:rerun-if-changed=../../vba/calcforms` and `cargo:rerun-if-changed=../../vba/extra` (directory paths only, not individual `.cls`/`.bas` files). Modifying an existing VBA source file in place does not update its parent directory's mtime, so Cargo can skip re-running `build.rs` while recompiling `library.rs` (`include_str!`), causing `OUT_DIR/library.image` and `library.txt` to drift out of sync with `library::project()` (potentially panicking at `office.rs:708` if module counts diverge or executing stale bytecode).

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/build.rs:10-17, 30-37`
  - `CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:686-712`

- **Minimal Fix:**
  - Enumerate every `.cls`/`.bas` file under `../../vba/calcforms` and `../../vba/extra` in `build.rs` and emit `cargo:rerun-if-changed=<file>` for each file in addition to the directories.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

The audited slice relies on the following cross-crate contracts and invariants that Pass 3 must verify against actual callers and callees across `DnaCalc`, `CalcForms`, and `CalcVBA`:

1. **Module-name hygiene from `calcvba-office` / `calc-vba` / `calc-host-vba` (VIOLATED — see P2-15-02):**
   - `office::WorkbookForm::module_and_generated_lines`, `office::support_modules`, and `sheet::sheet_controls_module` assume callers only pass valid VBA identifiers for form and worksheet module names. In reality, `calcvba-office::valid_name` (`CalcVBA/crates/calcvba-office/src/lib.rs:556-567`) only forbids filesystem characters and control chars, and `DnaCalc/crates/calc-vba/src/calcforms.rs:181-206` + `DnaCalc/crates/calc-host-vba/src/lib.rs:1211, 1233` forward those names unvalidated. Pass 3 should check every caller of `compose`, `compose_sheet`, `support_modules`, and `sheet_controls_module` in `DnaCalc`.
2. **ActiveX control name & anchor geometry from `calc-doc` / `calc-host-vba`:**
   - `sheet::read_control` (`sheet.rs:218`) does NOT validate `name` (validation only happens later in `SheetControls::members` at `sheet.rs:335`). `DnaCalc/crates/calc-host-vba/src/lib.rs:1010-1012` overwrites `control.{left,top,width,height}` from `host.anchor_rectangle(...)`; `office.rs:767-774` assumes these `f64` values are finite (non-`NaN`, non-`inf`). Pass 3 should verify `host.anchor_rectangle` never produces non-finite floats and that `calc-host-vba` handles `SheetControls::members()` errors without leaving partial sheet state.
3. **Precompiled `library.image` / `extra.image` ABI lockstep across `DnaCalc` ↔ `CalcForms` ↔ `CalcVBA`:**
   - `calcforms-calcvba-adapter/build.rs:21-30` compiles `library.image` using `CalcForms`'s `calcvba-host`, while `DnaCalc/crates/calc-vba/src/runtime/mod.rs:364` loads `library_image()` with `DnaCalc`'s `calcvba-host`. This assumes `DnaCalc` and `CalcForms` always resolve to the exact same `CalcVBA` revision in `Cargo.lock` and that `Mode::WindowsFaithful` bytecode is portable to `wasm32` hosts. Pass 3 should verify `calcvba-host`'s `from_image` validation on version/format mismatch.
4. **Single-face `FontId` assumption vs `calcforms-pal` `FontFace` / `DnaCalc/crates/calc-form-pane` (VIOLATED — see P2-15-03):**
   - `calcforms-pal-win::GdiClassicShaper` and `AbGlyphShaper` assume `SurfaceDispatch` only ever requests `key.font == self.font_id` (`FontId(1)`). Meanwhile `calc-form-pane/src/letters.rs:53-59` creates a fresh `AbGlyphShaper::new(key.font, font)` per call (avoiding the mismatch), whereas `calcforms-bootstrap` and `calcforms-workbook` pass a single fixed `FontId(1)` shaper directly into `SurfaceFactory`, which breaks whenever VBA emits any `FontId != FontId(1)`. Pass 3 should check all `SurfaceFactory::with_shaper` call sites across `DnaCalc` and `CalcForms`.
5. **Scene DAG acyclicity & coordinate finiteness from `calcforms-pal` / `SurfaceDispatch`:**
   - `calcforms-pal-win/src/raster.rs` (`SkiaSink`) and `calcforms-pal-web/src/lib.rs` (`Painter`) rely on `calcforms_pal::scene::render_full` / `render_damage` not recursing infinitely on cyclic `SceneNode.children` (flagged as Pass 1 H1) and assume `SceneNode` / `TextRun` coordinates are finite (`gdi_glyph_mask` and `draw_text` overflow on `NaN`/extreme coordinates — see P2-15-04).
6. **`tiny_skia::Pixmap` byte-size invariant & `softbuffer` buffer-length invariant:**
   - `raster.rs:158` (`clear_device_rect`), `raster.rs:308` (`ensure_mask`), and `raster.rs:975` (`blend_pixel`) rely on `tiny_skia::Pixmap::new(w, h)` enforcing `w * h * 4 <= i32::MAX` so `(row * w + x) * 4` does not overflow `i32`/`u32`.
   - `window.rs:323` (`PresentPlan::Damaged`) additionally assumes `softbuffer::Surface::buffer_mut()` always returns a slice of length `>= width * height` matching `window.inner_size()` after `surface.resize(width, height)`.
7. **Single-thread / non-reentrant `thread_local!` canvas in `calcforms-pal-web`:**
   - `calcforms-pal-web::CanvasShaper` (`lib.rs:12-25`) implements `TextShaper` (which is `Send + Sync` when stored in `SharedShaper = Arc<dyn TextShaper + Send + Sync>`) while secretly relying on a `thread_local! RefCell<Option<Canvas>>`. It assumes all `MeasureText`/`MeasureBatch` calls happen on the exact same thread that called `CanvasShaper::new`, that only one canvas/form uses `CanvasShaper` at a time, and that `CANVAS.with_borrow` is never re-entered mutably (e.g., calling `CanvasShaper::new` inside a `shape()` callback would panic on `RefCell` borrow conflict).
8. **Window-event callback & `OxRuntime` ownership in `calcforms-pal-win::run_scene_window`:**
   - `window.rs:222-236` assumes `on_event` does not panic (if it panics inside winit's `ApplicationHandler::window_event`, on Windows/macOS/Linux FFI callbacks from the OS message pump, unwinding across platform event-loop FFI boundaries risks abort or UB depending on `winit`'s catch-unwind wrapper). Pass 3 should verify panic/unwind safety across `winit` callbacks and `DnaCalc/crates/calc-form-pane`'s Win32 `WndProc`.
9. **Picture global cache (`calcforms_pal::picture::Picture::keep`) called during codegen:**
   - `office.rs:907-910` (`picture_state`) calls `Picture::keep(file)` inside `WorkbookForm::omitted()` (`office.rs:117`) AND again inside `module_and_generated_lines()`/`control_state()` (`office.rs:306, 488, 902`), leaking image bytes into `calcforms-pal`'s process-global `PICTURES` map even when merely inspecting `form.omitted()` without ever running the form! Pass 3 should verify lifecycle/eviction of `PICTURES` across workbook close/reload in `DnaCalc`.
