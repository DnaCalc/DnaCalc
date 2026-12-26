# Pass 1 Cartography: CalcForms Workspace, Cross-Repo Dependencies & Third-Party Attack Surface

**Audit Baseline Date:** 2026-12-25  
**Scope:**
1. `CalcForms` workspace (`CalcForms`, HEAD `cd7c5016`) — all 6 workspace crates, embedded VBA runtime library, and browser experiments.
2. Cross-repo git pin drift (`DnaCalc` HEAD `b05b5053`, `CalcVBA` HEAD `23401755`, `CalcForms` HEAD `cd7c5016`).
3. Related ecosystem crates (`DnaCalc/platform/calc-oracle-excel`, `DnaCalc/tools/{com-descriptor,touchstone-client,xtask,xtask-harness}`, `Touchstone`, `DnaCalc-Research`).
4. Third-party external dependency risk & version duplication across `DnaCalc/Cargo.lock`, `CalcForms/Cargo.lock`, and `CalcVBA` manifests.

---

## 1. Executive Summary

- **CalcForms Safety Posture:** All 6 Rust crates in `CalcForms` (17,683 total LOC; ~14,193 non-test LOC) enforce `#![forbid(unsafe_code)]` / `unsafe_code = "forbid"`. Zero `unsafe` lines exist in `CalcForms` Rust code; all native FFI/unsafe behavior is delegated to third-party crates (`dwrote`, `clipboard-win`, `winit`, `softbuffer`, `tiny-skia`, `web-sys`) and to `DnaCalc/crates/calc-form-pane` (83 `unsafe` lines on the host side). The bulk of form/control semantics lives in **27,861 LOC of VBA** (`vba/calcforms`: 22,437 LOC; `vba/extra`: 5,424 LOC), precompiled at Cargo build time by `calcforms-calcvba-adapter/build.rs` into embedded bytecode (`library.image` / `extra.image`).
- **Top CalcForms Attack Surfaces:**
  1. **Unbounded recursion / cycle stack overflow DoS** in `calcforms-pal/src/scene.rs:1179-1223` (`render_node`) when `ScenePatch` JSON from VBA introduces a child cycle.
  2. **Unbounded global static & per-session memory leaks + silent 53-bit FNV-1a hash collisions** (`calcforms-pal/src/picture.rs:32,57-61,104-110`, `calcforms-pal/src/scene.rs:196,214-228`, `calcforms-calcvba-adapter/src/surface.rs:196-203,526-535,639-649`).
  3. **Binary parsing & VBA source generation boundary** from untrusted Office `.xlsm`/`.frm`/`.frx`/MS-OFORMS streams (`calcforms-calcvba-adapter/src/designer.rs`, `office.rs`, `sheet.rs`; plus a 16-bit PNG IHDR dimension bug in `calcforms-pal/src/picture.rs:131-133`).
  4. **Windows & Web PAL panic paths + DirectWrite per-call resource churn** (`calcforms-pal-win/src/text.rs:214,431,448-465`, `raster.rs:634`, `window.rs:259,273,299,321-329`; `calcforms-pal-web/src/lib.rs:35,47,278`).
  5. **Wasm32 portability hazards** in `calcforms-calcvba-adapter/src/surface.rs:45,215,498,551,556` (`std::time::Instant::now()`, `std::env::var_os()`), and absence of `[package.metadata.dnacalc] portability` metadata.
- **Cross-Repo Pin Drift:** Minimal right now — **1 commit behind HEAD** on both `CalcVBA` (`94111d37` → `23401755`, fixing bare-name lookup in document modules) and `CalcForms` (`b99f5fac` → `cd7c5016`, bumping its `CalcVBA` rev to `23401755`). However, `CalcForms` embeds build-time compiled `CalcVBA` bytecode images (`library.image`), creating a tight binary coupling invariant whenever `DnaCalc` and `CalcForms` drift across `CalcVBA` image-format changes.
- **Third-Party Dependency Surface:** `DnaCalc/Cargo.lock` contains **774 unique crates (852 instances, 68 duplicated crates)** including **three JS engines** (`v8`, `rquickjs`/`rquickjs-sys`, `boa_engine`), Cranelift JIT + stackful coroutines (`corosensei`) + executable memory (`region`), `libffi`, `rkyv`, `cfb`, `zip`, `quick-xml`, `regress`, `pulldown-cmark`, `resvg`/`krilla`, `webview2-com`/`wry`/`webkit2gtk`/`objc2`, and **5 simultaneous major versions of `windows-sys`** (`0.45.0`, `0.52.0`, `0.59.0`, `0.61.2`, `0.101.0`). `CalcVBA` has **no committed `Cargo.lock`**.

---

## 2. CalcForms Workspace Architecture & Crate DAG

### 2.1 Workspace Inventory (`CalcForms/Cargo.toml`)

All 6 workspace members are `edition = "2021"`, `version = "0.0.0"`, `license = "MIT"`, `publish = false`, and enforce `unsafe_code = "forbid"`. None declare `[package.metadata.dnacalc] portability`.

| Crate | Rust LOC (total / non-test) | `unsafe` | Role | Key External / CalcVBA Deps |
|---|---:|---:|---|---|
| `calcforms-pal` | 4,775 / 3,449 | 0 (`forbid`) | Control-blind retained `Scene`, `ScenePatch`, `UiEvent`, `Picture` store, `AccessibilitySnapshot`, FNV-1a headless oracle | `serde` |
| `calcforms-calcvba-adapter` | 6,695 / 5,747 | 0 (`forbid`) | `CalcForms.Surface` (`PortableDispatch`), `CalcForms.Pump` (`FormSession`), `OxRuntime`, MS-OFORMS CFB parser/rewriter (`designer.rs`), VBA source composer (`office.rs`, `sheet.rs`), precompiled VBA library (`build.rs`) | `cfb 0.10`, `serde_json`, `calcvba-{host,host-api,symbol,hal,com,runtime}` + optional `files` (`calcvba-office`) & `engine` (`calcvba-{bind,bundle,engine,oxir}`) |
| `calcforms-pal-win` | 3,559 / 2,222 | 0 (`forbid`) | Desktop PAL backend: `winit` window + `softbuffer` present + `tiny-skia` raster + `ab_glyph` / Windows `dwrote` GDI-classic text + `clipboard-win` | `calcforms-pal`, `tiny-skia 0.11`, `ab_glyph 0.2`, `winit 0.30`, `softbuffer 0.4`; Windows-only: `clipboard-win 5`, `dwrote 0.11.5` |
| `calcforms-pal-web` | 282 / 282 | 0 (`forbid`) | Browser PAL backend: HTML5 2D canvas `CanvasShaper` + `Painter` (`PrimSink`) | `calcforms-pal`, `web-sys =0.3.94` |
| `calcforms-headless-runner` | 713 / 713 | 0 (`forbid`) | Deterministic test/profiling runner over `OxRuntime` + `SurfaceFactory` + `StubShaper` + virtual clock | `calcforms-calcvba-adapter`, `calcforms-pal`, `serde`, `serde_json`, `calcvba-{bind,bundle,com,hal,engine,oxir,runtime,symbol}` |
| `calcforms-bootstrap` | 1,151 / 416* | 0 (`forbid`) | Thin desktop executable assembling `OxRuntime` + `calcforms-pal-win` window loop (`main.rs`, `calcforms-workbook.rs`) | `calcforms-pal`, `calcforms-calcvba-adapter`, `calcforms-pal-win`, `serde_json`, `calcvba-*` |

*\*Note: `calcforms-bootstrap/src/main.rs` has `#[cfg(test)]` at line 27? No — let's note its test module starts early or check `main.rs` — non-test production code in `lib.rs` (156) + `input.rs` (166) + `bin/calcforms-workbook.rs` (68) + `main.rs` CLI.*

**Non-workspace browser experiments** (`CalcForms/experiments/`):
- `experiments/form-in-browser` (`cdylib`, wasm32): depends on `calcforms-calcvba-adapter` (`default-features = false, features = ["files"]`), `calcforms-pal-web`, `calcvba-symbol`.
- `experiments/dialog-in-browser` (`cdylib`/`rlib`, wasm32): depends on `calcforms-calcvba-adapter` (`default-features = false`), `calcforms-pal`, `calcforms-pal-web`, `calcvba-*`, AND `dna-skin-runtime = { path = "../../../dnacalc/apps/dna-skin-runtime" }` (lowercase `dnacalc` path — fails on case-sensitive Linux filesystems where the repo is `DnaCalc`).

**Embedded VBA Library (`CalcForms/vba/`):**
- `vba/calcforms/` (22,437 LOC across 43 `.cls`/`.bas` modules + 6 `runtime/*.vba` templates): owns the MSForms object model (`UserForm`, 14 intrinsic controls, `Controls`, `Pages`, `Tabs`, `Font`, `OxReducer`, `OxInteractionManager`, `OxSceneBuilder`, `OxControlPaint`, `OxFrmMaterializer`, `OxAccessibilityService`).
- `vba/extra/` (5,424 LOC across 12 `.cls`/`.bas` modules): extra DNA Calc UI controls (`ColorPalette`, `Gallery`, `MenuList`, `RibbonButton`, `RibbonGroup`, `SheetTabs`, `Slider`, `SpinEdit`, `TreeList`).

### 2.2 Crate Dependency DAG & DnaCalc Integration

```
                          ┌───────────────────────┐
                          │     calcforms-pal     │  (control-blind Scene, UiEvent, Picture, A11y)
                          └───────────┬───────────┘
               ┌──────────────────────┼──────────────────────┐
               ▼                      ▼                      ▼
     ┌──────────────────┐   ┌──────────────────┐   ┌───────────────────────────┐
     │ calcforms-pal-web│   │ calcforms-pal-win│   │ calcforms-calcvba-adapter │◄── build.rs compiles
     │  (Canvas2D/WASM) │   │ (winit/skia/dwr) │   │  (Surface/Pump/OxRuntime/ │    vba/{calcforms,extra}
     └──────────────────┘   └─────────┬────────┘   │   designer/office/sheet)  │    -> library.image
                                      │            └──────┬─────────────┬──────┘
                                      │                   │             │
                          ┌───────────▼───────────┐       │   ┌─────────▼────────────────┐
                          │  calcforms-bootstrap  │◄──────┘   │ calcforms-headless-runner│
                          └───────────────────────┘           └──────────────────────────┘

=== DnaCalc Workspace Consumers (via git rev b99f5fac) ===
  DnaCalc/crates/calc-vba          ──► calcforms-calcvba-adapter (default-features=false), calcforms-pal
  DnaCalc/crates/calc-form-pane    ──► calcforms-pal, calcforms-pal-win   [native-only, 83 unsafe lines]
  DnaCalc/crates/calc-form-drawing ──► calcforms-pal                      [portable, 0 unsafe]
  DnaCalc/apps/dna-forms           ──► calcforms-calcvba-adapter (default-features=false), calcforms-pal
```

**Architectural invariant enforced by CalcForms:** `calcforms-pal`, `calcforms-pal-win`, and `calcforms-pal-web` are **control-blind** — they have zero dependency on `CalcVBA` or `calcforms-calcvba-adapter`. All control state, hit routing, focus traversal, validation (`BeforeUpdate`/`Exit`/`QueryClose`), and immediate-mode scene authoring live in VBA (`OxReducer` + `OxSceneBuilder`).

### 2.3 Form/Control Lifecycle, Event Dispatch & Rendering Pipeline

Two distinct execution paths exist over the same VBA library:

1. **Direct VM3 Object Session Path (`OxRuntime` — `calcforms-calcvba-adapter/src/runtime.rs`, feature `engine`):**
   - Used by `calcforms-bootstrap` and `calcforms-headless-runner` (desktop/headless tests).
   - Compiles `MSForms` library + composed workbook form project via `calcvba_bind::bind_projects` → `calcvba_oxir::elaborate` → `calcvba_engine::Engine::prepare_image_session` (`office.rs:158-178`).
   - Registers `CalcForms.Surface` (`SurfaceFactory`) into `PortableComProjection` (`office.rs:168-170`).
   - Host normalizes OS events (`winit` → `UiEvent` → `RuntimeInput`) and calls `OxRuntime::dispatch_event_turn`, which invokes `CalcFormsHostDispatch*` / `CalcFormsHostPerform*` on the form VBA object.
   - VBA reducer returns a `'|'`-delimited effect log; if `"repaint"` was not already performed, host calls `runtime.render()`, causing VBA `OxSceneBuilder` to invoke `CalcForms.Surface.MeasureBatch` / `SubmitPatch(json)`.
   - On `Drop`, `OxRuntime::drop` (`runtime.rs:702-714`) releases `form` and `default_host` `ObjectRef`s and calls `session.drain_object_terminations()` so `Class_Terminate` runs while the VM is alive.

2. **Non-Blocking Parked-Macro / Embedded Host Path (`FormSession` — `calcforms-calcvba-adapter/src/session.rs`, AND `DnaCalc/crates/calc-vba/src/calcforms.rs`):**
   - Used in `DnaCalc` (both desktop & browser/WASM) and `experiments/form-in-browser` without `calcvba-engine`/JIT (`default-features = false`).
   - Embeds precompiled `library_image()` + stripped `library_declarations()` (`office.rs:686-697`) compiled at build time (`build.rs:20-38`).
   - VBA's `UserForm.Show` runs a loop in `WorkbookFormLifetime.vba` that calls `CalcForms.Pump.NextInput` via `PortableDispatch`. When no input is queued, `Pump::invoke("nextinput")` calls `calcvba_hal::wait::request()` (`session.rs:205`) which parks the CalcVBA macro and yields control back to the host event loop (`Step::Form(OpenForm)` or `Step::Prompt(Prompt)`).
   - **Important integration detail:** `DnaCalc/crates/calc-vba/src/calcforms.rs:50-64` implements its **own** `CalcForms.Pump` and `SURFACE`/`WINDOWS`/`SHEETS`/`PROJECTS` state in **8 `thread_local!` statics**, bypassing `calcforms-calcvba-adapter::session::FormSession` while sharing `SurfaceFactory`, `WorkbookForm`, `designer`, `sheet`, and `library_image()`.

3. **Worksheet ActiveX Controls Path (`calcforms-calcvba-adapter/src/sheet.rs`):**
   - Reads `xl/activeX/activeX*.bin` (raw CLSID + MS-OFORMS record or CFB `/contents` stream) via `sheet::read_control` (`sheet.rs:218-251`), generates `Public WithEvents` members inside the sheet's class module (`sheet.rs:328-395`), and writes modified control properties back byte-preservingly via `sheet::write_control` (`sheet.rs:257-301`) + `designer::rewritten`.

---

## 3. CalcForms Attack Surface & Verified Hotspots

### 3.1 Trust Boundaries

| Boundary | Untrusted Input | Entry Point | Risk Class |
|---|---|---|---|
| **Office File → MS-OFORMS Binary Decoder** | `.xlsm`/`.xlsb`/`.frm`/`.frx`/ActiveX `.bin` CFB storages | `calcforms-calcvba-adapter/src/designer.rs:355`, `office.rs:541-653`, `sheet.rs:218-301` | Malformed binary parsing, OOM, panics, VBA codegen injection |
| **Persisted Form → Generated VBA Source** | Form name, control names, captions, properties, values, `original_source` | `calcforms-calcvba-adapter/src/office.rs:249,272-533,742-755` | Code injection, parser desync, out-of-bounds parent/page indexing |
| **VBA Runtime → `CalcForms.Surface` COM Seam** | Untrusted/buggy VBA calls to `BeginScene`, `SubmitPatch(json)`, `MeasureText`, `MeasureBatch`, `FontId`, `KeepPicture`, `ProfileMark`, `SwitchIsSet` | `calcforms-calcvba-adapter/src/surface.rs:211-557` | Cycle stack overflow in renderer, unbounded memory growth, env probing, wasm32 `Instant` panic, font-id panic on Windows |
| **Embedded Picture Bytes → Header Parser & Global Cache** | Raw BMP/GIF/PNG/JPEG/ICO/WMF/EMF bytes from workbooks or VBA `KeepPicture` | `calcforms-pal/src/picture.rs:37-181` | Unbounded process-global leak, silent 53-bit hash collision, PNG 16-bit dimension truncation |
| **Retained `Scene` → Desktop / Web Rasterizer** | Arbitrary `SceneNode` geometry, `TextRun`, `FontId`, `DamageSet` | `calcforms-pal-win/src/{raster,text,window}.rs`, `calcforms-pal-web/src/lib.rs` | `expect()`/`assert_eq!` panics, unchecked buffer indexing, DirectWrite resource churn, div-by-zero scale |

### 3.2 Concrete Hotspot Catalog (`<repo>/<path>:<line>`)

#### H1 — Unbounded Cycle Recursion / Stack Overflow DoS in Scene Renderer (HIGH)
- **Location:** `CalcForms/crates/calcforms-pal/src/scene.rs:1179-1223` (`render_node`) and `scene.rs:961-1065` (`Scene::apply_patch`).
- **Evidence:** `apply_patch` deserializes arbitrary `ScenePatch` JSON from VBA (`surface.rs:313`) and upserts `SceneNode`s with arbitrary `children: Vec<NodeId>` without checking for cycles or DAG invariants. While `refresh_extent_chain` (`scene.rs:918`) guards parent cycles and `extent_of` (`scene.rs:869`) carries a `visited: &mut HashSet<NodeId>`, `render_node` (`scene.rs:1215-1217`) unconditionally recurses on `for child in &node.children { render_node(...) }` with **no visited set and no recursion depth cap**. A single `SubmitPatch` where root node `0` lists `children: [0]` (or any 2-cycle) triggers an immediate stack overflow crash in `render_full` / `render_damage` / `SkiaSink` / `Painter`.

#### H2 — Unbounded Process-Global & Per-Session Memory Leaks + Silent Hash Collisions (HIGH)
- **Global picture cache (`CalcForms/crates/calcforms-pal/src/picture.rs:32,55-62,104-110`):**
  - `static PICTURES: Mutex<BTreeMap<u64, Arc<Picture>>>` stores full raw `Vec<u8>` bytes for every picture ever loaded across all workbooks/sessions and **never evicts**.
  - Keyed by a **53-bit FNV-1a hash** (`(hash >> 11).max(1)` at line 109) with no byte comparison on insert (`pictures.entry(handle.0).or_insert_with(...)` at lines 58-60) — hash collisions silently return another workbook's/control's image!
  - Cross-session info leak: any VBA code that guesses/knows an `ImageHandle` can reference a picture cached by a prior workbook in the same process.
- **Global font face registry (`CalcForms/crates/calcforms-pal/src/scene.rs:196,214-228`):**
  - `static FACES: Mutex<Vec<String>>` grows without bound whenever VBA calls `CalcForms.Surface.FontId(name, style)` (`surface.rs:222-231`); never cleared.
- **Per-session `SurfaceState` unbounded growth (`CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:196-203,526-535,639-649`):**
  - Every `SurfaceDispatch` call unconditionally pushes to `state.calls: Vec<String>` (`surface.rs:527`) even when profiling is disabled, and `state.text_runs: BTreeMap<u64, TextRun>` (`surface.rs:203,648`) caches every measured text run forever (surviving `BeginScene`). In a long-lived `DnaCalc` session (`DnaCalc/crates/calc-vba/src/calcforms.rs:53` keeps a single thread-local `SURFACE` across forms!), every keystroke / dynamic caption leaks `TextRun` + call-log entries permanently.
  - Furthermore, `store_run` (`surface.rs:640-647`) only checks `text_run_id` hash collisions via `debug_assert!` — in release builds, collisions silently overwrite!

#### H3 — Windows PAL Panics & DirectWrite Per-Call Overhead (HIGH)
- **`GdiClassicShaper` `assert_eq!` panic (`CalcForms/crates/calcforms-pal-win/src/text.rs:431-434`):**
  - `assert_eq!(key.font, self.font_id, "requested face differs from loaded face")` panics if VBA calls `MeasureText` or `MeasureBatch` with any `FontId` other than the single face loaded for the window (which VBA can trivially obtain via `Surface.FontId("Arial", 0)` or any integer!).
- **DirectWrite `.expect()` panics on rasterization & shaping (`CalcForms/crates/calcforms-pal-win/src/raster.rs:634`, `text.rs:449,451,463,465`):**
  - `gdi_glyph_mask` (`text.rs:256-258`) returns `Err("glyph mask exceeds the raster allocation limit")` when `width * height > 16_777_216` (easily triggered by large font size / scale / wide run). `raster.rs:634` calls `.expect("rasterize retained Windows glyph run")` on that `Result`, **panicking the desktop host process** instead of clipping or returning an error.
  - Both `gdi_glyph_mask` (`text.rs:214,259,299`) and `GdiClassicShaper::shape_with_font_rounding` (`text.rs:448-451`) re-clone/re-wrap the entire TTF buffer into a new DirectWrite `FontFile`, `FontFace`, `GdiInterop`, `BitmapRenderTarget`, and `RenderingParams` on **every single draw/shape call** — severe CPU/memory/COM amplification under rapid text redraws.
- **Window present loop `.unwrap()` and slice indexing (`CalcForms/crates/calcforms-pal-win/src/window.rs:259,273,299,321-329`):**
  - `self.surface.as_mut().unwrap()` (lines 259, 299) and unchecked `buffer[span.clone()]` / `pixels[span.start * 4..span.end * 4]` (lines 323-325) relying on `device_damage_rects` clamping invariants and `buffer.len() == width_px * height_px`.

#### H4 — Binary Parsing Bugs & VBA Source Code Generation Boundary (MEDIUM-HIGH)
- **PNG 32-bit IHDR dimension bug (`CalcForms/crates/calcforms-pal/src/picture.rs:131-133`):**
  - `pixels(PictureKind::Png, be16_at(18)?.into(), be16_at(22)?.into())` reads only the low 16 bits of PNG's 32-bit big-endian width (bytes 16..20) and height (bytes 20..24) and never verifies the `IHDR` chunk type at bytes 12..16. Any PNG with width/height ≥ 65536 (or crafted bytes) misreports its size; a 65536×10 PNG reports width 0 and is rejected, while 65537×10 reports width 1.
- **MS-OFORMS binary parser & rewriter (`CalcForms/crates/calcforms-calcvba-adapter/src/designer.rs` — 1,848 non-test LOC):**
  - Parses untrusted CFB storages (`cfb 0.10`) with caps `MAX_STREAM = 4 MiB`, `MAX_CONTROLS = 2048`, `MAX_DEPTH = 8` (`designer.rs:15-17`). Uses checked arithmetic in `Bytes::take` (`designer.rs:660-668`) and `Bytes::text` (`designer.rs:686-705`), and validates `control.name` with `valid_name` (`designer.rs:375`). Needs deep Pass 2 review of `rewritten()` / `write_control` (`sheet.rs:257-301`) and `Bytes::record()` bitmask/padding/string edge cases (e.g., `1 << bit` at line 720 if `bit >= 64` or `left()` underflow if `at > len`).
- **VBA source code generation (`CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:249,272-533,742-755,896`):**
  - Generates VBA class/module source by string interpolation of `self.name`, `control.name`, `page.name`, `control.value` (unquoted at `office.rs:515` for MultiPage/TabStrip and `office.rs:896` for ScrollBar/SpinButton!), `control.properties` (`office.rs:308,466,490,504`), and `forms` in `support_modules` (`office.rs:747`).
  - `WorkbookForm::module_and_generated_lines` (`office.rs:272-427`) does **not** re-validate `self.name`, `control.name`, `page.name`, `control.value`, or `parent`/`page` indices (`self.controls[parent]` / `.pages[page]` at `office.rs:458-459` will panic on invalid indices if constructed programmatically or if `designer` invariants break).
  - Heuristic declaration/procedure split (`office.rs:285-296`) scans for `"Sub"|"Function"|"Property"` in the first two whitespace tokens — vulnerable to false matches on comments (e.g., `' Sub helper`), `Declare Sub`, or `Type`/`Enum` fields, which can misplace generated `Implements ICalcFormsLifecycle` / `WithEvents` declarations into invalid syntax.
  - `office.rs:273-279` rejects any form whose `original_source` contains the substring `"calcformshost"` (case-insensitive), even inside comments or string literals.

#### H5 — Web PAL Panics, Silent Stubs & Thread-Local State (MEDIUM)
- **Location:** `CalcForms/crates/calcforms-pal-web/src/lib.rs` (282 LOC).
- **Hotspots:**
  - `thread_local! { static CANVAS: RefCell<Option<Canvas>> }` (`lib.rs:12-14`): `CanvasShaper::shape` calls `canvas.as_ref().expect("a canvas before the first text")` (`lib.rs:35`) and `canvas.measure_text("Hg").expect("text metrics")` (`lib.rs:47`) — panics WASM instance if uninitialized or if browser throws on `measureText`.
  - `CanvasShaper::shape` calls `canvas.measure_text` in a loop for every prefix (`text.char_indices()` at lines 43-46): $O(n^2)$ string measurement / JS interop crossings for long strings!
  - `paint(canvas, scene, scale)` (`lib.rs:270-282`): computes `pixel: 1.0 / scale` (`lib.rs:278`) with no zero/non-finite guard (`scale == 0.0` yields `inf`, corrupting strokes/edges).
  - `Prim::DrawImage { .. } => {}` (`lib.rs:241`): silently drops all images on Web! `Prim::Gradient` (`lib.rs:149-154`) and `solid()` (`lib.rs:82-89`) only render the first stop as a flat solid fill.

#### H6 — Wasm32 Portability & Surface Contract Gaps (MEDIUM)
- **`Instant::now()` in portable adapter (`CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:45,215,498`):**
  - `calcforms-calcvba-adapter` (with `default-features = false`) is compiled for `wasm32-unknown-unknown` in `DnaCalc` (`calc-vba`, `dna-forms`) and `experiments/{form,dialog}-in-browser`. Calling `std::time::Instant::now()` on `wasm32-unknown-unknown` **panics at runtime** (`time not implemented on this platform`). Today it only avoids crashing because `profiling_timings_enabled()` (`surface.rs:556`) checks `std::env::var_os("CALCFORMS_PROFILE_TIMINGS")` which returns `None` on wasm32 — a fragile implicit guard.
- **Environment variable probing from VBA (`surface.rs:548-553`):**
  - `CalcForms.Surface.SwitchIsSet(name)` checks `name.starts_with("CALCFORMS_") && std::env::var_os(&*name).is_some()`. While restricted to the `CALCFORMS_` prefix, it exposes host environment presence to untrusted workbook VBA and uses `std::env` in a portable crate.
- **Surface member reflection mismatch (`surface.rs:233-236` vs `270-280`):**
  - `SurfaceDispatch::invoke` implements `"KeepPicture"`, but `SurfaceDispatch::member_names()` omits `"KeepPicture"`.
- **Host-side `DnaCalc/crates/calc-vba/src/calcforms.rs:50-64`:**
  - Uses 8 `thread_local!` `RefCell`/`Cell` statics (`SURFACE`, `DRAWN`, `WINDOWS`, `DUE`, `ANSWER`, `NEXT_WINDOW`, `SHEETS`, `PROJECTS`). Reentrant `RefCell::borrow_mut()` across VBA callbacks / modal form nesting / `DoEvents` is a high-risk panic vector (flagged for Pass 2!).
- **Custom `Drop` & panic in `OxRuntime` (`CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:648,702-714`):**
  - `OxRuntime::form()` calls `self.form.as_ref().expect("attached runtime form")` (`runtime.rs:648`). `Drop` takes `self.form` and `self.default_host` and runs `drain_object_terminations()`, which executes arbitrary VBA `Class_Terminate` code during Rust `drop` (potentially while unwinding!).

---

## 4. Cross-Repo Git Pin Drift & Bytecode Coupling

### 4.1 Pin Matrix (as of 2026-12-25)

| Consumer Repo / Manifest | Target Repo | Pinned Commit | Target HEAD | Drift |
|---|---|---|---|---|
| `DnaCalc` (`calc-vba`, `calc-vba-debug`, `calc-doc`, `calc-host-vba`, `dna-forms`, `dna-calc-desktop`, `xtask-harness`, `workbook-cases`) | `CalcVBA` | `94111d37d61f0ab4004919f994e3711b066cf75b` | `234017553dd312421b185315f38c3b2a35aed4df` | **1 commit behind** |
| `DnaCalc` (`calc-vba`, `calc-form-pane`, `calc-form-drawing`, `dna-forms`) | `CalcForms` | `b99f5fac63e8f386efa81ff4d552b0241acab237` | `cd7c501643c4b264986413ad6ade4ff1d40ade93` | **1 commit behind** |
| `CalcForms` (`Cargo.toml` metadata, `calcforms-{bootstrap,calcvba-adapter,headless-runner}`, `experiments/*`) | `CalcVBA` | `234017553dd312421b185315f38c3b2a35aed4df` | `234017553dd312421b185315f38c3b2a35aed4df` | **0 commits (aligned)** |

*(Note: `DnaCalc/Cargo.lock` locks `CalcForms@b99f5fac` and `CalcVBA@94111d37` cleanly to a single revision of each repo — because `CalcForms@b99f5fac` itself pinned `CalcVBA@94111d37`, Cargo resolves a single unified graph with zero duplicate `calcvba-*` crate copies.)*

### 4.2 Exact Changes in Drift Window

1. **`CalcVBA` (`94111d37..23401755`) — 1 commit:**
   - `23401755` (`dc-jiaqa`): *"A bare name in a document module is the document's own member before the application's"* — modifies `crates/calcvba-bind/src/lib.rs` (+23/-9) and adds `crates/calcvba-host/tests/it/service_early_binding.rs` (+85).
   - **Impact on `DnaCalc`:** Until `DnaCalc` bumps its `CalcVBA` + `CalcForms` pins together, bare `Range("A1")` in a worksheet module or `Worksheets` in `ThisWorkbook` still resolves to the `Application`'s active sheet/workbook instead of the owning document module.
2. **`CalcForms` (`b99f5fac..cd7c5016`) — 1 commit:**
   - `cd7c5016` (`dc-jiaqa`): *"Use CalcVBA 234017553"* — pin bump only across `Cargo.toml`, `Cargo.lock`, 3 crate manifests, and 2 experiment manifests.

### 4.3 Structural Cross-Repo Coupling Risks

1. **Build-time precompiled bytecode coupling (`CalcForms/crates/calcforms-calcvba-adapter/build.rs:20-38`):**
   - `build.rs` compiles `vba/calcforms` and `vba/extra` using `calcvba_host::Module::to_image()` into `OUT_DIR/{library,extra}.image`, which `DnaCalc/crates/calc-vba/src/runtime/mod.rs:364` loads via `load_project_with_compiled_references`.
   - If `DnaCalc` ever updates `CalcVBA` without simultaneously updating `CalcForms` (so Cargo pulls two different `CalcVBA` revisions into the same workspace), `build.rs` would compile `library.image` with `CalcForms`'s `CalcVBA` revision while `calc-vba` loads it with `DnaCalc`'s `CalcVBA` revision — risking silent ABI/bytecode incompatibility or duplicate `calcvba-*` type mismatches.
2. **Missing `CalcVBA/Cargo.lock`:** `CalcVBA` does not commit a `Cargo.lock` at repo root, meaning standalone `CalcVBA` builds float transitive dependency versions independently of `DnaCalc/Cargo.lock` and `CalcForms/Cargo.lock`.
3. **Cross-repo `CalcForms` vs `DnaCalc` crate version skew:** e.g. `CalcForms/Cargo.lock` locks `zip 2.6.1`, `rkyv 0.8.16`, `clipboard-win 5.4.1`, `ab_glyph 0.2.32`, whereas `DnaCalc/Cargo.lock` locks `zip 4.6.1`, `rkyv 0.8.18`, `clipboard-win 5.5.0`, `ab_glyph 0.2.33`.

---

## 5. Related Ecosystem Crates & Tooling Audit Scope Assessment

| Path / Crate | LOC | `unsafe` | Scope Classification | Key Observations & Hotspots |
|---|---:|---:|---|---|
| `DnaCalc/platform/calc-oracle-excel` | 7,482 | 10 sites | **Tooling / Test Oracle (Medium priority)** | Native-only Excel capture runner. Uses `unsafe` Win32 APIs in `isolation.rs:571-672` (`CreateToolhelp32Snapshot`, `Process32FirstW/NextW`, `OpenProcess`, `WaitForSingleObject`, `TerminateProcess`, `CloseHandle`) and `capture.rs:334` (`GetLocalTime`). Spawns `reg.exe`, PowerShell, and Excel worker processes (`capture.rs:262`, `isolation.rs:275,964`). Must uphold clean-room / owned-PID-only termination invariants. |
| `DnaCalc/tools/com-descriptor` | 1,277 | **44 sites** | **Dev Tool (Low-Medium priority)** | Native-only Windows COM type-library reader (`windows =0.61.3`). Heavy `unsafe` raw pointer dereferencing over `ITypeLib`/`ITypeInfo`, `FUNCDESC`, `VARDESC`, `ELEMDESC`, `ARRAYDESC`, `std::slice::from_raw_parts`, and `VARIANT` (`typelib.rs:212-815`). Risk: crashes/UB on malformed `.tlb`/`.olb`/`.dll` files; note `CoInitializeEx` without `CoUninitialize` and potential `ReleaseFuncDesc`/`ReleaseVarDesc` leaks on early `?` returns (e.g., `typelib.rs:637-703`, `709-730`!). |
| `DnaCalc/tools/touchstone-client` | 1,566 | 0 | **Dev/Oracle Infra (Low-Medium priority)** | Native-only blocking Unix/TCP socket client (`touchstone/1` protocol). Length-prefixed JSON framing (`MAX_FRAME = 64 MiB`, `SOCKET_TIMEOUT = 10s`, `RECONNECT_WINDOW = 90s`). **18+ `.lock().unwrap()` calls** (`lib.rs:795-1308`) will cascade-panic on mutex poisoning; reader thread handles reconnects and frame routing. |
| `DnaCalc/tools/xtask` | 7,452 | 0 | **Build/CI Governance (Low priority)** | Product-independent workspace checks (`arch.rs`, `licence.rs`, `check.rs`, `nightly.rs`, `health.rs`). Enforces `tools/xtask/architecture.json` layering & `portability` rules on `DnaCalc` crates (does **not** audit `CalcForms` or `CalcVBA` internals). |
| `DnaCalc/tools/xtask-harness` | 92,282 | 5 sites | **Test/Fuzz/Packaging Harness (Low priority)** | Product-linked harness (`corpus`, `compare`, `bench`, `fuzz`, `site`, `capture`, `witness`). Exports `#[unsafe(no_mangle)] pub unsafe extern "system" fn MdCallBack12` (`main.rs:375-382`) forwarding to `calc_xll_host::dispatch`; also `PostMessageW` (`app_clean.rs:1409`) and `__cpuid` (`witness.rs:2222`). Depends on `tungstenite =0.30.0` (WebDriver BiDi), `calc-xll-host`, `calc-macro-security`, `calc-vba`. |
| `DnaCalc/tools/excel-service` | Python | N/A | **Out of Rust scope (Note only)** | Python `touchstone/1` answer broker (`service.py`, `policy.py`, `client.py`, etc.) scheduled to migrate into `Touchstone`. |
| `Touchstone` | 0 Rust | 0 | **Out of scope (Docs only)** | Charter & docs only (`README.md`, `CHARTER.md`, `docs/`); zero Cargo/Rust code yet. |
| `DnaCalc-Research` (`racer` / `symbolic-racer`) | 14,879 | 1 site (`annuity_early.rs:40`) | **Out of shipping product scope** | Standalone research workspace (`edition = "2024"`, `resolver = "3"`) comparing formula kernels via path deps into `../../DnaCalc/crates/{calc-func,calc-host}`, `calc-verdict`, `dna-calc-worker`. Not shipped in product binaries. |
| **Other `DnaCalc/tools/*`** | — | — | **Support tooling** | `calc-verdict` (shared verdict path), `small-copy` (Brotli packer), `smart-fuzz`, `ui-fuzz`, `workbook-cases`, `x87-atlas` (raw x87 instructions — hardware research tool). |
| **DnaCalc CalcForms Bridge Crates** *(cross-ref to Desktop/VBA teams)* | 5,507 | **83 in `calc-form-pane`** | **IN PRODUCT SCOPE (High priority)** | `calc-form-pane` (1,039 LOC, **83 `unsafe` lines**, native Win32/HWND form hosting), `calc-vba/src/calcforms.rs` (828 LOC, 8 `thread_local!` globals), `calc-form-drawing` (580 LOC, portable SVG/draw), `dna-forms` (3,060 LOC, portable). |

---

## 6. External Third-Party Dependency Risk & Duplication Audit

### 6.1 Lockfile Inventory Summary

| Workspace | Lockfile | Unique Crates | Total Instances | Duplicated Crates | Git Crates |
|---|---|---:|---:|---:|---:|
| `DnaCalc` | `DnaCalc/Cargo.lock` | 774 | 852 | **68** | 30 (`CalcVBA` + `CalcForms`) |
| `CalcForms` | `CalcForms/Cargo.lock` | 311 | 331 | **17** | 23 (`CalcVBA`) |
| `CalcVBA` | *(none committed)* | — | — | — | 0 |

### 6.2 High-Risk Native / Unsafe / Security-Sensitive Third-Party Crates

| Category | Crate(s) & Locked Version(s) | Direct Consumers | Security / Soundness / Maintenance Risk |
|---|---|---|---|
| **JavaScript Engines (3×!)** | `v8 152.2.0`, `rquickjs 0.12.0` (`rquickjs-sys 0.12.2`), `boa_engine 0.22.0` | `calc-js-host` (all 3!), `calc-office-js` (`rquickjs`) | Massive C++/C FFI attack surface (V8 + QuickJS), GC/sandbox escape risk when executing untrusted Office.js / JS add-in scripts, huge binary/supply-chain footprint from shipping three separate JS runtimes. |
| **JIT & Executable Memory** | `cranelift-{jit,codegen,frontend,module,native} 0.133.3`, `wasmtime-internal-jit-icache-coherence 46.0.3`, `corosensei 0.3.4`, `region 3.0.2`, `memmap2 [0.2.3, 0.9.12]` | `calcvba-jit`, `calcvba-wasm-code`, `softbuffer`, `winit`, `fontdb` | RWX/W^X page transitions (`region`/`cranelift-jit`), raw inline-asm stack switching (`corosensei`) interacting with Rust unwinding/TLS/COM STA, and ancient `memmap2 0.2.3` (from 2021, pulled by `cranelift-jit` or `softbuffer`? Verify in Pass 2!). |
| **Dynamic FFI & Shared Libs** | `libffi 5.2.0`, `libloading 0.8.9` | `calc-xll-host`, `calcvba-com`, `calcvba-runtime`; `x11rb`/`dlib`/`clang-sys` | Arbitrary C ABI call marshalling (`Declare`, XLL, COM) via C `libffi` — type/calling-convention mismatches cause instant memory corruption. |
| **Zero-Copy Deserialization** | `rkyv 0.8.18` (`0.8.16` in CalcForms) | `calcvba-automation`, `calcvba-runtime` | Must verify all untrusted/cross-process buffers use validated `rkyv::access` (`bytecheck`) rather than `access_unchecked`! |
| **Binary / Archive / XML / Font / Vector Parsers** | `cfb 0.10.0`, `zip 4.6.1` (`2.6.1` in CalcForms), `quick-xml [0.37.5, 0.41.0]`, `miniz_oxide [0.8.9, 0.9.1]`, `flate2 1.1.11`, `brotli 9.1.6`, `png [0.17.16, 0.18.1]`, `jpeg-encoder 0.7.1`, `resvg 0.50.0`, `usvg 0.50.0`, `krilla 0.8.2`, `skrifa [0.42.1, 0.49.0]`, `ttf-parser 0.25.1`, `ab_glyph 0.2.33`, `fontdb 0.24.0`, `wasmparser [0.240.0, 0.264.0]` | `calc-doc`, `calc-xml`, `calc-host-vba`, `calcforms-calcvba-adapter`, `calc-chart-render`, `calc-grid-draw`, `dna-ext-sdk`, `calcvba-office` | Primary untrusted-file attack surface (zip bombs, XML entity/depth bombs, malformed CFB/OLE streams, malformed TTF/SVG/PNG). Note `cfb 0.10` is used across 7 crates. |
| **Regex & Markdown-to-HTML** | `regress 0.12.0`, `pulldown-cmark 0.13.6` | `calcvba-lib`, `boa_engine`; `dna-view-notebook`, `xtask-harness` | `regress` is a backtracking ECMAScript regex engine (ReDoS risk if exposed to untrusted workbook data/macros without step limits). `pulldown-cmark` outputs raw HTML if rendered into WebView2/WebKitGTK/DOM without sanitization (XSS risk in `dna-view-notebook`). |
| **Cryptography** | `aes 0.8.4`, `sha1 [0.10.7, 0.11.0]`, `sha2 [0.10.9, 0.11.3]`, `ed25519-dalek 2.2.0`, `pkcs8 0.10.2`, `der 0.7.10` | `calc-doc` (OOXML encryption), `calc-host`, `calc-xll-host`, `calcvba-hal`, `tungstenite` | Check `calc-doc` AES/OOXML decryption error handling & padding/IV handling; verify `sha1` is used only for legacy Office/WebSocket protocols, never security-critical signing. |
| **OS / GUI / WebView Bindings** | `windows [0.61.3, 0.62.2]`, `windows-sys [0.45.0, 0.52.0, 0.59.0, 0.61.2, 0.101.0]`, `winapi 0.3.9`, `dwrote 0.11.5`, `clipboard-win 5.5.0`, `webview2-com [0.38.2, 0.39.1]`, `wry 0.58.2`, `webkit2gtk 3.1.0`, `gtk 0.19.0`, `glib 0.22.11`, `objc2 [0.5.3, 0.6.5]`, `winit 0.30.13`, `softbuffer 0.4.8`, `tiny-skia [0.11.4, 0.12.0]` | `calc-platform-desktop`, `calc-com-host`, `calc-form-pane`, `calc-hosting-ffi`, `calcforms-pal-win`, `calcvba-*` | Massive FFI surface + legacy `winapi 0.3.9` (via `dwrote 0.11.5`, `crossterm`, `fslock`). Dual `webview2-com` (`0.38.2` + `0.39.1`) and dual `objc2` (`0.5.3` + `0.6.5`) risk duplicate COM/ObjC shim bloat and subtle trait/type incompatibilities. |
| **Networking / WebSocket** | `tungstenite 0.30.0`, `http`, `httparse`, `gloo-net`, `url` | `dnacalc`, `xtask-harness` | Check `dnacalc` usage of `tungstenite` (WebSocket server/client bind address, auth, message size limits). |

### 6.3 Notable Duplicate Major Versions in `DnaCalc/Cargo.lock` (68 total)

- **Windows bindings explosion:** `windows-sys` (**5 versions**: `0.45.0`, `0.52.0`, `0.59.0`, `0.61.2`, `0.101.0`), `windows-link` (**4 versions**: `0.1.3`, `0.2.1`, `0.100.0`, `0.101.0`), `windows` (`0.61.3`, `0.62.2`), `windows-core` (`0.61.2`, `0.62.2`), `windows-targets` (`0.42.2`, `0.52.6`), `webview2-com` (`0.38.2`, `0.39.1`).
- **macOS `objc2` split:** 9 crates duplicated across `0.2.2`/`0.5.3` (`winit` via `calcforms-pal-win`) vs `0.3.2`/`0.6.5` (`calc-platform-desktop`).
- **Graphics / Parsing / Compression splits:** `tiny-skia` (`0.11.4` via `calcforms-pal-win` vs `0.12.0` via `calc-form-pane`/`resvg`), `png` (`0.17.16` vs `0.18.1`), `quick-xml` (`0.37.5` vs `0.41.0`), `miniz_oxide` (`0.8.9` vs `0.9.1`), `skrifa` (`0.42.1` vs `0.49.0`), `read-fonts` (`0.39.2` vs `0.46.0`), `wasmparser`/`wasm-encoder` (`0.240.0` vs `0.264.0`), `memmap2` (`0.2.3` vs `0.9.12`).
- **Crypto / Core splits:** `sha1` (`0.10.7`, `0.11.0`), `sha2` (`0.10.9`, `0.11.3`), `digest` (`0.10.7`, `0.11.3`), `getrandom` (`0.2.17`, `0.4.3`), `hashbrown` (`0.14.5`, `0.16.1`, `0.17.1`), `rustix` (`0.38.44`, `1.1.6`), `syn` (`2.0.119`, `3.0.9`), `thiserror` (`1.0.69`, `2.0.21`).

---

## 7. Prioritized Ordered Audit Queue (Pass 2 & Pass 3)

| Priority | Slice ID | Target Files / Crates | Focus of Pass 2 / Pass 3 Deep Audit |
|---:|---|---|---|
| **P0** | **CF-1** | `CalcForms/crates/calcforms-pal/src/{scene.rs,picture.rs}` + `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs` | Scene DAG cycle/depth DoS in `render_node`; global static cache eviction & collision handling (`PICTURES`, `FACES`, `SurfaceState.text_runs`/`calls`); PNG 32-bit IHDR parser bug + BMP/JPEG/ICO/WMF/EMF bounds/overflow audit; wasm32 `Instant::now()` / `std::env` audit. |
| **P0** | **CF-2** | `CalcForms/crates/calcforms-calcvba-adapter/src/{designer.rs,office.rs,sheet.rs}` | Deep audit of MS-OFORMS binary parser & byte-preserving rewriter (`designer.rs`, `sheet.rs`) against crafted CFB/record inputs; VBA source code generation injection, unvalidated `control.value`/`properties`, out-of-bounds `parent`/`page` indexing, and declaration/procedure split edge cases (`office.rs`). |
| **P1** | **CF-3** | `CalcForms/crates/calcforms-pal-win/src/{text.rs,raster.rs,window.rs}` + `CalcForms/crates/calcforms-pal-web/src/lib.rs` | Eliminate `assert_eq!`/`expect()`/`unwrap()` panics on untrusted `FontId` / oversized glyph masks / missing canvas; verify `window.rs` damage-rect buffer slicing; evaluate DirectWrite per-call COM allocation churn; audit Web PAL `scale == 0.0`, $O(n^2)$ `measure_text`, and missing `DrawImage`/`Gradient`. |
| **P1** | **CF-4** | `DnaCalc/crates/calc-vba/src/calcforms.rs` + `DnaCalc/crates/calc-form-pane/src/*` + `CalcForms/crates/calcforms-calcvba-adapter/src/{session.rs,runtime.rs}` | Audit `DnaCalc`'s 8 `thread_local!` `RefCell` globals for reentrancy panics across modal forms / `DoEvents` / callbacks; audit **83 `unsafe` lines** in `calc-form-pane` (HWND/Win32/GDI lifetimes); audit `OxRuntime::drop` unwinding & `FormSession` parked-macro state machine invariants. |
| **P2** | **DEP-1** | `DnaCalc/Cargo.lock`, `CalcForms/Cargo.lock`, `CalcVBA` manifests (cross-cutting with JS/JIT/Doc/Platform audits) | Verify `rkyv` validated vs unchecked deserialization; audit `pulldown-cmark` HTML output sanitization in `dna-view-notebook`; audit `regress` ReDoS exposure in `calcvba-lib`; verify `memmap2 0.2.3` consumer & CVEs; verify `tungstenite` usage in `dnacalc`; check `Cargo.lock` policy for `CalcVBA` and pin-sync governance for `library.image`. |
| **P3** | **TOOL-1** | `DnaCalc/tools/com-descriptor/src/typelib.rs`, `DnaCalc/platform/calc-oracle-excel/src/isolation.rs`, `DnaCalc/tools/touchstone-client/src/lib.rs` | Audit 44 `unsafe` COM `ITypeInfo` raw pointer / leak-on-error paths in `com-descriptor`; verify PID/creation-time ownership invariants in `calc-oracle-excel/isolation.rs`; review `touchstone-client` mutex-poisoning `.unwrap()`s and framing bounds. |
