# Pass 2 Deep Correctness & Systems Audit: Slice P2-14 (CalcForms Core PAL, Scene, Picture & Surface/Runtime Adapter)

**Audit Baseline Date:** 2026-12-25  
**Repository & Revision:** `CalcForms` HEAD `cd7c5016` (pinned `CalcVBA` rev `23401755`)  
**Audited Files:**
- `CalcForms/crates/calcforms-pal/src/{lib.rs, scene.rs, picture.rs, accessibility.rs, input.rs}`
- `CalcForms/crates/calcforms-calcvba-adapter/src/{lib.rs, surface.rs, session.rs, runtime.rs, host_services.rs}`
- Cross-checked against `CalcForms/vba/calcforms/runtime/{WorkbookFormLifetime.vba, WorkbookFormHost.vba}` and `CalcVBA/crates/{calcvba-engine, calcvba-vm3, calcvba-host, calcvba-hal}`

**Safety Posture Note:** Both crates enforce `#![forbid(unsafe_code)]`; there is zero `unsafe` Rust code in this slice. All findings below are safe-Rust crash/abort (stack overflow, double-panic abort, OOM, integer overflow/wrap, wasm32 panic), CPU/memory DoS, silent data corruption, cross-session data exposure, and state-machine/contract violations verified by tracing concrete production execution paths.

**Finding Summary:**
- **CRITICAL:** 0
- **HIGH:** 5
- **MEDIUM:** 5
- **LOW:** 2

---

## Findings

### [HIGH] Unbounded Cycle Recursion & Exponential DAG DoS in `Scene::apply_patch`, `absolute_transform`, and `render_node` (`CalcForms/crates/calcforms-pal/src/scene.rs:823-856, 985-1051, 1179-1223`)

- **Failure Mechanism:**
  Untrusted workbook VBA submits arbitrary `ScenePatch` JSON directly into `Scene::apply_patch` via `CalcForms.Surface.SubmitPatch` (`surface.rs:313, 325`). `Scene::apply_patch` performs zero structural validation on `node.parent` or `node.children`, creating three concrete crash/hang paths:
  1. **Immediate stack overflow inside `Scene::apply_patch` itself (`parent` cycle):** On `NodeEdit::Upsert(node)` (`scene.rs:1015-1020`) or `NodeEdit::Reorder` (`scene.rs:1040-1044`), `apply_patch` mutates `self.nodes` first and then calls `self.absolute_transform_memo(id, &mut memo)`. `absolute_transform_memo` (`scene.rs:841-856`) does not record `id` in a `visiting` set before recursing on `parent`. A single JSON patch upserting `NodeId(0)` with `"parent": 0` (or a 2-node parent cycle `1 <-> 2`, or a `Reorder` setting `parent: Some(id)`) recurses infinitely and aborts the host process with a stack overflow *during `SubmitPatch`*, before any renderer is even invoked. (Notably, `refresh_extent_chain` at `scene.rs:918` explicitly comments `// A parent cycle: fall back to a full rebuild rather than loop`, confirming parent cycles were anticipated elsewhere but left unguarded here.)
  2. **Infinite loop + OOM in `Scene::absolute_transform` (`scene.rs:823-836`):** Walks `while let Some(node_id) = cur { ... chain.push(node.transform); cur = node.parent; }` with no visited check or hop bound; a parent cycle loops forever while growing `chain: Vec<Affine>` until OOM abort.
  3. **Stack overflow & exponential DAG hang in `render_node` (`scene.rs:1179-1223`):** While `extent_of` (`scene.rs:879`) guards `children` cycles via `visiting.insert(id)`, `render_node` (called by both `render_full` and `render_damage`, and therefore by `HeadlessSink`, `calcforms-pal-win`, `calcforms-pal-web`, and `DnaCalc/crates/calc-form-drawing`) unconditionally recurses on `for child in &node.children { render_node(...) }` with no `visiting` set, no depth limit, and no visit budget:
     - A single `Upsert` with `NodeId(0)` having `children: [0]` passes `apply_patch` cleanly and immediately stack-overflows in `render_full`/`render_damage`.
     - A 41-node acyclic diamond DAG (`N_0 -> [N_1, N_1]`, ..., `N_39 -> [N_40, N_40]`) passes `extent_of` in $O(V+E)$ time (because `extent_of` memoizes `cache`), yet causes `render_node` to execute $2^{40}$ recursive calls (CPU hang DoS).
     - A deep linear chain (e.g., 10,000 nested nodes) overflows small stacks (especially 1 MiB Windows/WASM stacks).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/scene.rs:823-836` (`Scene::absolute_transform`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:841-856` (`Scene::absolute_transform_memo`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:985-1051` (`Scene::apply_patch` calling `absolute_transform_memo` after mutating `self.nodes`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:1179-1223` (`render_node`, called by `render_full:1166` and `render_damage:1175`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:313-325` (`SurfaceDispatch::submit_patch`)

- **Minimal Fix:**
  1. Add a `visiting: &mut HashSet<NodeId>` guard (plus max-depth/hop cap) to `absolute_transform`, `absolute_transform_memo`, and `render_node`, and track a total visited-node budget in `render_node` (e.g., rejecting or stopping once visits exceed `scene.nodes.len()` or a tree-uniqueness invariant).
  2. Enforce single-parent tree / acyclicity and bounded node/child counts inside `Scene::apply_patch` *before* committing mutations (returning a new `SceneError::InvalidGraph` / `SceneError::LimitExceeded` variant, or rejecting patches where any node appears as a child more than once or forms a cycle).

---

### [HIGH] Unbounded Process-Global `PICTURES` Cache Leak, Cross-Session Exposure, Silent 53-bit FNV-1a Collisions, and `keep_svg` Size Aliasing (`CalcForms/crates/calcforms-pal/src/picture.rs:32-68, 104-110`)

- **Failure Mechanism:**
  `Picture::keep` and `Picture::keep_svg` insert full raw image buffers (`Vec<u8>`) into a process-global `static PICTURES: Mutex<BTreeMap<u64, Arc<Picture>>>` (`picture.rs:32`) that is never cleared, evicted, or scoped to a session/workbook:
  1. **Unbounded OOM leak from untrusted VBA:** Any workbook macro can invoke `CreateObject("CalcForms.Surface").KeepPicture(bytes)` (`surface.rs:233-236, 731-743`). Because `measure()` only inspects header bytes (e.g., the first 10 bytes of `GIF89a\x01\x00\x01\x00`), a macro looping over 10-byte GIF headers followed by megabytes of distinct trailing bytes permanently allocates gigabytes in `PICTURES` until process OOM. Even benign long-lived sessions leak every picture from every closed workbook forever.
  2. **Cross-session / cross-workbook information exposure:** `Picture::of(ImageHandle)` (`picture.rs:65-68`) performs no session or workbook authorization. Any untrusted workbook's VBA that knows or guesses an `ImageHandle` can emit `Prim::DrawImage { image, .. }` in `SubmitPatch` and render pictures belonging to another open/closed workbook or application UI SVGs stored via `Picture::keep_svg` (`DnaCalc/apps/dna-forms/src/runtime.rs:467`).
  3. **53-bit non-cryptographic FNV-1a collision without content verification:** `number(bytes)` (`picture.rs:104-110`) truncates 64-bit FNV-1a to 53 bits (`(hash >> 11).max(1)`). `Picture::store` (`picture.rs:55-62`) does `pictures.entry(handle.0).or_insert_with(|| Arc::new(picture))` with **no comparison** of `bytes`, `kind`, `width`, or `height`. Because FNV-1a is non-cryptographic and algebraically invertible, an attacker can cheaply craft a colliding payload to poison the cache or hijack an existing handle (or hit birthday collisions naturally at $\sim 2^{26.5}$ images), silently displaying the wrong image with the wrong MIME type and dimensions.
  4. **Deterministic `keep_svg` size-aliasing bug (no collision needed) & missing dimension validation:** `Picture::keep_svg(source, width, height)` (`picture.rs:45-53`) hashes *only* `source.as_bytes()`, ignoring `width` and `height`. Calling `Picture::keep_svg(svg, 24.0, 24.0)` followed by `Picture::keep_svg(svg, 48.0, 48.0)` produces the exact same `ImageHandle`, and `or_insert_with` silently discards `(48.0, 48.0)` and returns the cached `(24.0, 24.0)` `Picture`! Furthermore, unlike `Picture::read` (`picture.rs:72`), `keep_svg` never validates `width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0`, allowing `NaN`, `Inf`, or negative dimensions into the store.

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/picture.rs:32` (`static PICTURES`)
  - `CalcForms/crates/calcforms-pal/src/picture.rs:37-68` (`Picture::keep`, `Picture::keep_svg`, `Picture::store`, `Picture::of`)
  - `CalcForms/crates/calcforms-pal/src/picture.rs:104-110` (`number` 53-bit FNV-1a)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:233-236, 731-743` (`keep_picture` VBA entry point)

- **Minimal Fix:**
  1. Replace the process-global `PICTURES` map with a session/workbook-scoped `PictureStore` (owned by `SurfaceFactory`/host session, or keyed by `(SessionId, ImageHandle)` with explicit drop/cleanup and a hard per-picture + total-byte cap, e.g., LRU eviction or weak refs).
  2. Include `kind`, `width.to_bits()`, and `height.to_bits()` in `keep_svg`'s hash/key (and validate `width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0`), and on key lookup in `store()` compare full `(kind, width, height, bytes)` — allocating a fresh non-colliding handle (linear probing / sequential ID + content dedup map) on hash collision rather than silently returning mismatched bytes.

---

### [HIGH] Unbounded Memory Leak & $O(T^2)$ Per-Frame Snapshot Cloning in `SurfaceState` + `debug_assert!`-Only TextRun Collision Check (`CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:105-118, 196-204, 526-536, 639-649`)

- **Failure Mechanism:**
  `SurfaceState` (`surface.rs:189-204`) accumulates unbounded history and cache data across the entire lifetime of a `SurfaceFactory` (and in `DnaCalc/crates/calc-vba/src/calcforms.rs:53`, a single thread-local `SurfaceFactory` persists across forms for the entire host session):
  1. **Unconditional `calls: Vec<String>` growth & $O(T^2)$ repaint amplification:** `SurfaceDispatch::invoke` calls `self.record_call(...)` (`surface.rs:248, 526-527`) on *every* `BeginScene`, `SubmitPatch`, `MeasureText`, `FontId`, `MeasureBatch`, and `KeepPicture` call — even when `CALCFORMS_PROFILE_TIMINGS` is unset. `state.calls.push(format!("{member}:{arg_count}"))` allocates a heap `String` per crossing and is **never cleared or bounded** (not even on `BeginScene`). Worse, every desktop/browser repaint calls `SurfaceFactory::snapshot()` (`calcforms-bootstrap/src/lib.rs:130`, `calcforms-bootstrap/src/main.rs:281`, `DnaCalc/crates/calc-vba/src/calcforms.rs:554, 720`, `DnaCalc/apps/dna-forms/src/runtime.rs:1040`), which **deep-clones the entire `state.calls` `Vec<String>`, `state.call_timings`, `state.last_patch_json`, and `state.scene`** (`surface.rs:107-117`) just to extract `.scene`. Over $T$ input/repaint turns, this causes $O(T)$ permanent memory growth and $O(T^2)$ cumulative heap cloning on the UI hot path.
  2. **Unbounded `text_runs: BTreeMap<u64, TextRun>` leak:** Every `MeasureText` / `MeasureBatch` call stores a `TextRun` (containing `Vec<PositionedGlyph>`, `CaretTable`, and `Box<str>`) into `state.text_runs` (`surface.rs:203, 379, 447, 648`), which explicitly survives `BeginScene` and has no capacity bound or eviction. Every keystroke in a `TextBox`, progress bar update, or untrusted VBA loop calling `MeasureText` permanently leaks `TextRun` allocations.
  3. **Release-mode silent overwrite on 64-bit FNV-1a `text_run_id` collision:** Both `store_run` (`surface.rs:640-648`) and `Scene::upsert_text_run` (`scene.rs:742-751`) guard collisions exclusively with `debug_assert!`. In release builds, a collision silently overwrites the stored `TextRun`; because `Scene::roll_up_frame_hash` intentionally excludes `Scene.text` (`scene.rs:682-690`), `frame_hash` and `SurfaceState.revision` do not advance, causing silent text corruption and missed repaints.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:105-118` (`SurfaceFactory::snapshot`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:189-204` (`SurfaceState`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:247-254, 519-537` (`record_call`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:639-649` (`store_run`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:741-752` (`Scene::upsert_text_run`)

- **Minimal Fix:**
  1. Add a lightweight `SurfaceFactory::scene_snapshot(&self) -> Result<Option<(u64, Scene)>, String>` method that clones only `(revision, scene)` without cloning `calls`, `call_timings`, or `last_patch_json`, and gate/cap `state.calls` (e.g., ring buffer or opt-in recording flag for tests/profiling).
  2. Cap `SurfaceState.text_runs` (e.g., bounded LRU cache, retaining all runs currently referenced by `state.scene` on eviction, plus a maximum caption byte length per measure request).
  3. On `text_run_id` collision in `store_run` / `upsert_text_run`, detect `(existing.key != run.key || existing.source != run.source)` at runtime (not `debug_assert!`-only) and either return an explicit error or allocate a collision-safe secondary key/disambiguated ID.

---

### [HIGH] `HeadlessSink` Integer Overflow/OOM, `NaN`-to-Full-Viewport Corruption, and 4.29B-Iteration Line-Stroke CPU DoS (`CalcForms/crates/calcforms-pal/src/scene.rs:54-60, 76-78, 975, 1281-1293, 1312-1399`)

- **Failure Mechanism:**
  `Scene::apply_patch` (`scene.rs:975`) unconditionally overwrites `self.surface = patch.surface` and accepts arbitrary `f32` geometry from `ScenePatch` JSON without validation. Note that while `serde_json` rejects literal `"NaN"`/`"Infinity"`, any valid JSON number such as `1e39` (within `f64::MAX`) is parsed by `serde_json` as `f64` and cast `as f32` to **`f32::INFINITY`**; combining `1e39` and `-1e39` (e.g., `RectF { x: 1e39, y: 0.0, w: -1e39, h: 10.0 }`, or `Affine::compose` with `sx: 0.0, tx: 1e39`) produces **`f32::NAN`**. Passing such a `Scene` to `HeadlessSink` / `render_headless_report` (or using `RectF` helpers in any backend) triggers four concrete failures:
  1. **Unchecked framebuffer size multiplication → wrap + OOB panic on 32-bit/wasm32, OOM abort on 64-bit (`scene.rs:1282`):**
     `let count = (surface.width as usize) * (surface.height as usize) * BYTES_PER_PIXEL;`
     - On 32-bit targets (including `wasm32-unknown-unknown`), `width = 65536, height = 65536` overflows `usize`: panics in debug builds, wraps to `0` in release builds, allocates `pixels = vec![0; 0]`, and then panics out-of-bounds at `self.pixels[offset..offset + BYTES_PER_PIXEL]` (`scene.rs:1329, 1370`).
     - On 64-bit targets, `width = 1_000_000, height = 1_000_000` attempts a 4 TB `vec![0; count]` allocation → immediate OOM abort.
     - In `fill_solid` / `fill_device_solid` (`scene.rs:1319-1320, 1360-1361`), `self.surface.width as i32` wraps negative whenever `surface.width > i32::MAX as u32`, and `device.x + device.width` can overflow `i32`.
  2. **4.29-billion-iteration CPU hang DoS in `HeadlessSink::stroke_line` (`scene.rs:1391-1398`):**
     `let steps = ((bx - ax).abs().max((by - ay).abs()).ceil() as u32).max(1);`
     `for step in 0..=steps { ... self.fill_device_solid(...); }`
     A single `Prim::Line` (or `Prim::Polygon` edge at `scene.rs:1554-1559`) with `a = (0, 0), b = (1e10, 0)` (or `1e39` → `Inf`) saturates `steps` to `u32::MAX` (`4_294_967_295`) and runs **4,294,967,296 loop iterations** without clipping the segment to the viewport or capping `steps`, hanging the thread.
  3. **`NaN` rectangles silently expand to fill the entire viewport (`scene.rs:54-60, 76-78, 1313`):**
     In Rust, `f32::max` and `f32::min` follow IEEE `maxNum`/`minNum` (returning the non-`NaN` operand). In `RectF::intersect(self, other)` (`scene.rs:54-60`):
     `x = NaN.max(clip.x) == clip.x`, `right = (NaN + NaN).min(clip.x + clip.w) == clip.x + clip.w`!
     Thus `RectF::new(NaN, NaN, NaN, NaN).intersect(self.clip)` silently returns `self.clip` (the entire surface), which then passes `rect_to_device` as finite and paints the whole framebuffer! Meanwhile `RectF::is_empty` (`self.w <= 0.0 || self.h <= 0.0`) returns `false` for `NaN`, allowing `NaN` rects into `DamageSet::rects` (`scene.rs:1079`).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/scene.rs:54-60, 76-78` (`RectF::intersect`, `RectF::is_empty`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:975` (`Scene::apply_patch` accepting unvalidated `patch.surface`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:1281-1293` (`HeadlessSink::new`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:1312-1332, 1353-1399` (`fill_solid`, `fill_device_solid`, `stroke_line`)

- **Minimal Fix:**
  1. In `RectF::is_empty`, treat any non-finite component as empty: `!(self.x.is_finite() && self.y.is_finite() && self.w.is_finite() && self.h.is_finite()) || self.w <= 0.0 || self.h <= 0.0`. In `RectF::intersect`, return `RectF::new(0.0, 0.0, 0.0, 0.0)` immediately if either operand is empty/non-finite.
  2. Validate `ScenePatch` surface dimensions (e.g., `<= MAX_SURFACE_DIM`) and finite `Affine`/`RectF`/`PointF` values in `Scene::apply_patch`, and use `checked_mul` + saturating `i64` coordinate clamping in `HeadlessSink::new`/`fill_solid`/`fill_device_solid` (adding a fallible `HeadlessSink::try_new` or capping dimensions).
  3. In `HeadlessSink::stroke_line`, reject non-finite endpoints, clip the line segment to `self.clip` (Cohen–Sutherland/Liang–Barsky) before stepping, and cap `steps` to `self.surface.width.max(self.surface.height).saturating_mul(2)`.

---

### [HIGH] `OxRuntime::drop` Executes Arbitrary VBA `Class_Terminate` During Panic Unwinding (Double-Panic Abort & Unbounded Destructor Hang) (`CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:702-714`)

- **Failure Mechanism:**
  `OxRuntime`'s custom `Drop` implementation (`runtime.rs:702-714`) unconditionally runs `self.session.release_class_instance(form)`, `self.session.release_class_instance(host)`, and `self.session.drain_object_terminations()`. Tracing into `CalcVBA` (`calcvba-engine/src/default_instances.rs:87-109` → `calcvba-vm3/src/lib.rs:828-835, 7898-7918` or `calcvba-jit/src/runtime.rs:350`) and `WorkbookFormLifetime.vba:590-597` proves this synchronously executes arbitrary user-authored VBA `UserForm_Terminate` / `Class_Terminate` procedures inside Rust's `Drop::drop`:
  1. **Double-panic process abort during unwinding:** `OxRuntime::drop` does not check `std::thread::panicking()`. If any panic occurs in the host while an `OxRuntime` is on the stack (for example, a panic in `calcforms-pal-win`'s `GdiClassicShaper`/`raster.rs`/`window.rs` or a poisoned callback), Rust unwinds through `OxRuntime::drop` and starts executing VBA `Class_Terminate` code. If that VBA handler invokes `CalcForms.Surface` / a panicking shaper / a host callback whose `RefCell` is already borrowed on the unwinding stack, Rust immediately aborts the entire process (`panic in a destructor during cleanup`).
  2. **Unbounded execution & silently dropped faults:** `drain_object_terminations()` executes with no guaranteed reset of step budget and discards all VBA faults (`calcvba-vm3/src/lib.rs:7915`, `calcvba-engine/src/default_instances.rs:105`), so an infinite loop in `UserForm_Terminate` hangs Rust object destruction indefinitely, while if `ProjectRuntimeSession` is in `SessionBackend::JitBusy` (`default_instances.rs:95, 107`), `Class_Terminate` is silently skipped.
  3. **Inconsistent lifecycle on failed `attach_with_host_services_and_args` (`runtime.rs:206-216`):** If `invoke_member_values(..., build_member, ...)` returns `Err`, `form` is dropped directly without calling `session.release_class_instance(form)` or `session.drain_object_terminations()`, leaving `form` un-terminated outside `session.object_owner`.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:199-224` (`OxRuntime::attach_with_host_services_and_args`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:702-714` (`impl Drop for OxRuntime`)
  - `CalcForms/vba/calcforms/runtime/WorkbookFormLifetime.vba:590-597` (`Class_Terminate` calling `CalcFormsHostPerformTerminate`)
  - `CalcVBA/crates/calcvba-engine/src/default_instances.rs:87-109` (`release_class_instance`, `drain_object_terminations`)
  - `CalcVBA/crates/calcvba-vm3/src/lib.rs:7898-7923` (`Vm3::maybe_drain`)

- **Minimal Fix:**
  1. In `OxRuntime::drop`, guard VBA termination execution with `if std::thread::panicking() { self.form.take(); self.default_host.take(); return; }` (avoiding re-entering VBA during unwind; still drop `form`/`default_host` before `session`), and provide an explicit `pub fn shutdown(mut self) -> Result<(), String>` method for normal deterministic teardown that callers invoke outside `Drop` and that can report/bound termination errors.
  2. In `attach_with_host_services_and_args`, release `form` via `session.release_class_instance(form)` if `build_member` fails.

---

### [MEDIUM] PNG 32-bit IHDR Dimension Truncation & Header Validation Bugs in `picture::measure` (`CalcForms/crates/calcforms-pal/src/picture.rs:83-86, 112-181`)

- **Failure Mechanism:**
  `measure()` parses untrusted workbook/VBA image headers with several concrete format bugs:
  1. **PNG 32-bit IHDR width/height read as 16-bit (`picture.rs:131-133`):**
     ```rust
     [0x89, b'P', b'N', b'G', ..] => {
         pixels(PictureKind::Png, be16_at(18)?.into(), be16_at(22)?.into())
     }
     ```
     Per ISO/IEC 15948, PNG `IHDR` stores 32-bit big-endian width at bytes `16..20` and height at bytes `20..24`. Reading only `be16_at(18)` and `be16_at(22)` silently drops the upper 16 bits and never verifies the full 8-byte PNG signature (`\x89PNG\r\n\x1a\n`), IHDR chunk length (`13` at `8..12`), or chunk type (`b"IHDR"` at `12..16`). A valid PNG with width `65536` has low 16 bits `0` and is erroneously rejected (`None`); a PNG with width `65537` silently reports width `1 px` (`0.75 pt`); corrupt non-PNG bytes starting with `\x89PNG` are accepted as valid PNGs.
  2. **BMP negative `biWidth` & unvalidated `biSize` (`picture.rs:119-127`):**
     `i32_at(18)?.unsigned_abs()` accepts negative `biWidth` (illegal in BMP; only `biHeight` may be negative for top-down DIBs) as well as `i32::MIN` (yielding `2_147_483_648` px), and the `else` branch accepts any `biSize != 12` (including `0`, negative, or `< 40`) without verifying that the DIB header is at least 40 bytes.
  3. **JPEG malformed segment length, missing EOI/SOS stop, and unchecked SOF length (`picture.rs:134-155`):**
     - `at += 2 + usize::from(be16_at(at + 2)?)` never checks that the JPEG segment length `Lp >= 2`; a crafted `Lp = 1` advances `at += 3` *inside* the length field itself, allowing spoofed markers.
     - Neither `0xD9` (EOI, which has no length field) nor `0xDA` (SOS, followed by entropy-coded scan data) stops the loop; `0xD9` falls into `_ =>` and reads past EOI into trailing garbage/embedded thumbnails.
     - SOF markers (`0xc0..=0xcf`) never verify that the segment length is `>= 8` before reading height (`at + 5..7`) and width (`at + 7..9`).
  4. **ICO 16-bit `idCount` truncated to 8 bits (`picture.rs:156-164`):**
     `[0, 0, 1 | 2, 0, count, ..] if *count > 0` checks only the low byte `bytes[4]` of the 16-bit LE `idCount` field (`bytes[4..6]`), erroneously rejecting valid ICO files with 256 (or any multiple of 256) entries where `bytes[4] == 0, bytes[5] == 1`.
  5. **`Picture::text()` float-to-`i64` / VBA `Long` mismatch (`picture.rs:83-86`):**
     `(side * 1000.0) as i64` silently saturates `NaN` → `0` and `Inf` → `i64::MAX`, and for large BMP/PNG/EMF headers (e.g., BMP `width = 3_000_000` → `2_250_000_000` milli-pt) emits values exceeding `i32::MAX` (`2_147_483_647`), overflowing VBA `Long` when parsed by `OxPicture`.

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/picture.rs:83-86` (`Picture::text`)
  - `CalcForms/crates/calcforms-pal/src/picture.rs:112-181` (`measure`)

- **Minimal Fix:**
  1. For PNG, check `bytes.get(0..8) == Some(b"\x89PNG\r\n\x1a\n")`, `be32_at(8)? == 13`, `bytes.get(12..16) == Some(b"IHDR")`, and read 32-bit `be32_at(16)?` and `be32_at(20)?`.
  2. For BMP, require `biSize == 12` or `biSize >= 40`, require `biWidth > 0`, and reject `biHeight == i32::MIN`.
  3. For JPEG, return `None` on `0xD9`/`0xDA`, require `len >= 2` for length-bearing segments, and require `len >= 8` on SOF segments.
  4. For ICO, check `u16_at(4)? > 0` and `bytes.len() >= 22`.
  5. Enforce a sane maximum pixel/point dimension bound (fitting within `i32` milli-points) in `Picture::read` and `Picture::keep_svg`.

---

### [MEDIUM] Wasm32 `Instant::now()` Panic Hazard & `HostPolicy`-Bypassing `std::env::var_os()` in Portable `surface.rs` (`CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:45, 215, 498, 548-557`)

- **Failure Mechanism:**
  `calcforms-calcvba-adapter` with `default-features = false` is compiled for `wasm32-unknown-unknown` and embedded in browser targets (`DnaCalc/crates/calc-vba`, `DnaCalc/apps/dna-forms`, `CalcForms/experiments/{form,dialog}-in-browser`). However, `surface.rs` unconditionally imports and calls `std::time::Instant::now()` and `std::env::var_os()`:
  1. **Runtime panic on `wasm32-unknown-unknown`:** `std::time::Instant::now()` (`surface.rs:215, 498`) panics unconditionally on `wasm32-unknown-unknown` (`time not implemented on this platform`). It avoids crashing today solely because `profiling_timings_enabled()` (`surface.rs:556`) reads `std::env::var_os("CALCFORMS_PROFILE_TIMINGS")`, which happens to return `None` on bare `wasm32-unknown-unknown` — an implicit, fragile guard that breaks under WASI or any runtime profiling toggle.
  2. **`HostPolicy` sandbox bypass via `SwitchIsSet` (`surface.rs:548-553`):** As the function's own doc comment notes (`surface.rs:546-547`), `SwitchIsSet` deliberately calls `std::env::var_os(&*name)` directly instead of going through CalcVBA's `ProcessEnvHal` / `HostPolicy` (`Environ`). Because `CalcForms.Surface` is accessible via `CreateObject("CalcForms.Surface")` to any workbook macro, untrusted VBA can probe the existence of any host `CALCFORMS_*` environment variable even when `HostPolicy` denies environment access, and this crate violates DNA Calc's portable-crate `std::env` boundary (and lacks `[package.metadata.dnacalc] portability` metadata).

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:45` (`use std::time::Instant;`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:215, 498` (`Instant::now()`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:548-557` (`switch_is_set`, `profiling_timings_enabled`)

- **Minimal Fix:**
  Gate `std::time::Instant` and `std::env::var_os` behind `#[cfg(not(target_arch = "wasm32"))]` (returning `false`/`None` on `wasm32`), and replace direct `std::env::var_os` in `SurfaceDispatch` with explicit host-injected configuration flags on `SurfaceFactory` (defaulting to disabled so untrusted macros cannot probe host environment variables).

---

### [MEDIUM] `FormSession` Parked-Macro State Desynchronization on Re-start, Errors, Prompt Mismatches, `read()`, and Modal Nesting (`CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:114-125, 137-163, 173-221, 394-508`)

- **Failure Mechanism:**
  `FormSession` splits parked-macro state between `calcvba_host::OwnedSession` (`waiting`/`suspended`) and `Pump`'s `Mutex<Waiting>` without keeping them synchronized across five concrete transitions:
  1. **`FormSession::start` wedges an already-parked session (`session.rs:394-398`):** `start()` executes `*self.pump.state() = Waiting::default()` *before* calling `self.session.call_bound_waiting(&bound, &[], u64::MAX)`. If a prior macro is still parked (`self.session.suspended != 0` at `calcvba-host/src/lib.rs:1656`), `call_bound_waiting` returns `Err(Error::Reentry)`. The previous macro remains parked inside `OwnedSession`, but `Waiting.open` and `Waiting.prompt` have been wiped — causing every subsequent `input()` to fail with `"no form waits for input"`, `answer()` with `"no prompt waits for an answer"`, and `start()` with `Reentry` until `cancel()` is called.
  2. **`FormSession::step` leaks stale `Waiting` state on VBA error / `End` / unclosed window (`session.rs:493-508`):** When `resume_waiting()` ends via an unhandled VBA runtime error or `End` statement (without `CalcFormsHostClosed` running), `step()` returns `Err(...)` via `?` without clearing `state.open`, `state.prompt`, or `state.turns`. Similarly, on `CallProgress::Returned` (if a macro directly invoked `Pump.Opened` without `Pump.Closed`), `state.open` stays non-empty. Subsequent `input()` calls pass the `state.open.is_empty()` check (`session.rs:422`), enqueue another turn, and hit `Error::Reentry` from `OwnedSession::resume_waiting()`.
  3. **`answer()` does not validate `Reply` variant against waiting `Prompt` (`session.rs:144-149, 432-441`):** `answer()` checks only `state.prompt.is_none()`, never whether `Prompt::MsgBox` matches `Reply::Button` or `Prompt::InputBox` matches `Reply::Text`. Passing `Reply::Text` for a `MsgBox` returns a `String` `Variant` from `UiInteractionHal::msg_box` (and `Reply::Button` returns an `i32` from `input_box`), violating VBA's return-type contract.
  4. **`read()` (`focus`/`accessibility`/`call`) discards `Step` and can return stale `answer` (`session.rs:459-483`):**
     - `read()` calls `self.turn(turn)?;` and discards its `Step` return value. If `session.call("Method", None)` invokes a VBA method that shows a `MsgBox`, opens a nested modal form, or unloads the form before `Pump.Answer` runs, `read()` silently drops the `Step::Prompt`/`Step::Form`/`Step::Returned` transition and returns `Err("the form gave no answer")`, desynchronizing the host UI from the macro's actual parked state.
     - `read()` does not clear `state.answer = None` before calling `self.turn(turn)`, so a previously recorded `answer` would be returned spuriously if the new turn does not call `Pump.Answer`.
     - `call()` interpolates `member` directly into `format!("call\t{member}\t{argument}")` without rejecting `\t`, which `WorkbookFormLifetime.vba:531` (`Split(Turn, vbTab, 3)`) splits into `Part(1)` and `Part(2)`.
  5. **Modal nesting breaks `pointer` restoration and ignores `window` ID on `NextInput` (`session.rs:118-119, 202-217`):** `Waiting` stores a single scalar `pointer: i32` across all nested modal forms. When an inner modal form sets `pointer` (e.g., `IBeam`) and closes (`"closed"` at `session.rs:214-217`), `"closed"` removes the inner window from `state.open` without restoring the outer form's pointer. Because the outer form's VBA field `CalcFormsHostPointer` (`WorkbookFormLifetime.vba:465`) still equals its old value, it never re-sends `Pump.Pointer`, leaving the outer form stuck with the inner form's mouse pointer. Furthermore, `Pump::invoke("nextinput")` ignores `args[0]` (the window ID), allowing non-topmost/arbitrary VBA calls to pop turns or park the macro even when `state.open` is empty (`step()` then errors `"the macro waits for nothing"`).

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:113-125` (`Waiting`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:137-163` (`Pump::ask`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:173-221` (`Pump::invoke`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:394-508` (`FormSession::{start, turn, answer, call, read, step}`)
  - `CalcForms/vba/calcforms/runtime/WorkbookFormLifetime.vba:452, 465-468, 530-536`

- **Minimal Fix:**
  1. In `FormSession::start`, reject early if `!state.open.is_empty() || state.prompt.is_some()` (or explicitly call `self.cancel()` if replacement is intended) *before* mutating `Waiting`.
  2. In `FormSession::step`, clear `Waiting` (`open`, `prompt`, `reply`, `turns`, `repeats`) on both `Err(_)` and `Ok(CallProgress::Returned(_))`.
  3. In `FormSession::answer`, match `(state.prompt.as_ref(), &reply)` to enforce `(Prompt::MsgBox { .. }, Reply::Button(_))` and `(Prompt::InputBox { .. }, Reply::Text(_))`.
  4. In `FormSession::read`, clear `state.answer = None` before `self.turn(turn)`, reject `\t` in `member`, and surface non-same-form `Step` transitions (or error clearly with the new `Step`) rather than silently dropping them.
  5. Track `pointer` per open window in `Waiting.open` (restoring the new top window's pointer on `"closed"`), and validate `window == state.open.last().map(|(id, _)| *id)` in `Pump::invoke("nextinput")`.

---

### [MEDIUM] Unbounded Process-Global `FACES` Font Registry Leak, $O(N^2)$ Contention, and Non-Deterministic Cross-Session `FontId` Serialization (`CalcForms/crates/calcforms-pal/src/scene.rs:196-245`)

- **Failure Mechanism:**
  `FontFace::id(name, style)` (`scene.rs:214-228`) interns arbitrary font face names into a process-global `static FACES: Mutex<Vec<String>>` (`scene.rs:196`):
  1. **Unbounded memory leak & $O(N^2)$ CPU under global mutex:** Directly reachable from untrusted VBA via `CalcForms.Surface.FontId(name, style)` (`surface.rs:222-231`). Every distinct string (of arbitrary byte length) is cloned and appended permanently to `FACES` with no eviction or length/count bound. Because lookup is a linear `faces.iter().position(...)` scan while holding the global mutex, registering $N$ unique names takes $O(N^2)$ time under a single process-wide lock. (Note: lock poisoning itself is recovered via `PoisonError::into_inner` at `scene.rs:218, 233`, so poisoning does not panic.)
  2. **Non-deterministic `FontId` numbering breaks `Scene` serialization and cross-session determinism:** `FontFace::id` assigns sequential integer IDs (`1 + (style & 15) + 16 * place`) based on process-wide first-use order across all workbooks/sessions/tests. However, `FontId(u64)` is hashed into `text_run_id` (`scene.rs:439`), into `SceneNode::content_hash` (via `Prim::DrawText.run`), and serialized into `Scene` (`scene.rs:193, 669`) **without serializing the `FACES` table**. Deserializing a `Scene` in another process (or after a different registration order) resolves `FontFace::of(id)` (`scene.rs:231-244`) to `"Tahoma"` (silent fallback) or the wrong font face entirely.

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/scene.rs:196-245` (`FACES`, `FontFace::id`, `FontFace::of`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:437-439` (`text_run_id` hashing `key.font.0`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:222-231` (`SurfaceDispatch::invoke("FontId")`)

- **Minimal Fix:**
  Replace the unbounded global `Vec<String>` with a bounded (e.g., max name length + max entries) session-scoped font table carried on `Scene` (or serialized alongside `Scene`), with a `HashMap<String, usize>` (lowercased) for $O(1)$ lookup so IDs are deterministic per scene, cannot leak across sessions, and round-trip cleanly across serialization.

---

### [MEDIUM] `Scene::apply_patch` Structural & Incremental Damage Inconsistencies (`Reorder`, Container Subtree Damage, Multi-Edit Transform Order, Surface/DPI Changes, Unsorted Deserialization) (`CalcForms/crates/calcforms-pal/src/scene.rs:765-767, 796-810, 975-1064`)

- **Failure Mechanism:**
  Five structural and incremental-invalidation bugs violate `Scene`'s documented invariant (`render_damage` equivalence to `render_full`):
  1. **`NodeEdit::Reorder { id, z, parent }` desynchronizes `parent` and `children` (`scene.rs:1034-1051`):** `Reorder` mutates `self.nodes[i].z` and `self.nodes[i].parent`, but never updates the old or new parent's `children: Vec<NodeId>`. Because `render_node` traverses `children` while `absolute_transform` / `absolute_transform_memo` traverses `parent`, reparenting via `Reorder` causes `damage` rects to be computed in the *new* parent's coordinate space while the node is still rendered inside the *old* parent!
  2. **Moving/hiding/removing a container misses unclipped/empty-bounds children in `damage` (`scene.rs:994-1029`):** When an `Upsert` moves or hides a container (or `Remove` deletes it), `apply_patch` only adds `old.bounds` and `node.bounds` to `damage` — not the container's `subtree_extent(id)`. For any container with empty `bounds` (`RectF(0,0,0,0)`, explicitly supported by `Extent::Unbounded` at `scene.rs:708`) or unclipped children extending outside `node.bounds`, `DamageSet::add` (`scene.rs:1079`) skips the empty rect, leaving ghost pixels on screen during `render_damage`.
  3. **Multi-edit transform + child update computes `before` damage with the *new* parent transform (`scene.rs:982-1021`):** If a single patch contains `Upsert(parent_moved)` followed by `Upsert(child)`, Edit 1 mutates `parent.transform` in `self.nodes` immediately; Edit 2 then calls `self.absolute_transform_memo(child, &mut memo)` for `before`, computing `child`'s pre-edit damage rect using `parent`'s *post-edit* transform instead of its pre-edit transform.
  4. **`surface` and `dpi` changes are invisible to `frame_hash`, `damage`, and `SurfaceState.revision` (`scene.rs:796-810, 975-976` & `surface.rs:337-339`):** A patch that changes `patch.surface` or `patch.dpi` with no node edits mutates `self.surface`/`self.dpi`, yet `roll_up_frame_hash` hashes only `self.nodes`, `damage` remains empty, and `SurfaceDispatch::submit_patch` does not bump `revision`.
  5. **Deserialized `Scene` breaks `binary_search_by_key` if `nodes` is unsorted (`scene.rs:669-676, 765-767`):** `Scene` derives `Deserialize` directly on `pub nodes: Vec<SceneNode>`, while `Scene::get` / `index_of` assume `nodes` is strictly sorted by `NodeId`. Unsorted deserialized JSON silently causes `Scene::get` to return `None` for resident nodes (and leaves `frame_hash == 0` and `extent_cache` empty).

- **Code Reference:**
  - `CalcForms/crates/calcforms-pal/src/scene.rs:669-705, 765-767` (`Scene` Deserialize & `index_of`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:796-810` (`roll_up_frame_hash`)
  - `CalcForms/crates/calcforms-pal/src/scene.rs:975-1064` (`Scene::apply_patch`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:337-339` (`revision` bump)

- **Minimal Fix:**
  1. On `Reorder`, update the old and new parent's `children` lists (or deprecate/remove `parent` reparenting in `Reorder` if parents own `children` exclusively via `Upsert`).
  2. When a container's `transform`/`visible`/`parent` changes or it is removed, add its pre- and post-edit `subtree_extent` (or full surface rect when `Extent::Unbounded`) to `damage`.
  3. Record all `before` damage rects (using pre-patch transforms) in a first pass over `patch.edits` before mutating `self.nodes`, then compute `after` rects in a second pass.
  4. If `patch.surface != self.surface || patch.dpi != self.dpi`, mark full-surface damage and bump `revision` in `submit_patch`.
  5. Add a custom `Deserialize` (or post-deserialize helper) for `Scene` that sorts/deduplicates `nodes` by `NodeId` and calls `recompute_frame_hash()`.

---

### [LOW] `SurfaceDispatch::member_names()` Omits `"KeepPicture"` & `MeasureBatch` Partial State Pollution / `milli_pt` Non-Finite Handling (`CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:233-236, 270-280, 317, 443-478, 585-599`)

- **Failure Mechanism:**
  1. **Reflection mismatch:** `SurfaceDispatch::invoke` (`surface.rs:233-236`) and `canonical_member` (`surface.rs:756-757`) expose `"KeepPicture"` (invoked by `WorkbookLifetime.vba:41`), but `SurfaceDispatch::member_names()` (`surface.rs:270-280`) omits `"KeepPicture"`. Any COM/DISPID/introspection path built from `member_names()` cannot discover `"KeepPicture"`.
  2. **Partial mutation on `MeasureBatch` error (`surface.rs:444-478`):** `measure_batch` inserts all shaped runs into `state.text_runs` under the lock at lines 444-449 *before* validating metric ranges with `milli_pt_i32(...)` at lines 457-472. If any metric overflows `i32` (e.g., VBA passes `SizeMilliPt = 2_147_483_647` with `"AAA"`, yielding `advance ≈ 3.22e9 > i32::MAX`), `measure_batch` returns `Err(...)` while leaving all runs permanently inserted in `state.text_runs`.
  3. **Silent `NaN` / unbounded `Inf` conversion in `milli_pt` (`surface.rs:585-587`):** `(f64::from(points) * 1000.0).round().max(0.0) as i64` silently converts `NaN` into `0` (because `f64::max` returns `0.0` for `NaN`) and `Inf` into `i64::MAX` (`9223372036854775807`), which `MeasureText` and `format_caret_stops` emit unchecked into VBA strings.
  4. **`last_patch_json` mutated before validation (`surface.rs:317`):** `state.last_patch_json = Some(payload)` runs before checking `st.scene.is_some()` or `apply_patch`, retaining arbitrarily large rejected/stale JSON payloads in `SurfaceState`.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:233-236, 270-280, 756-757` (`KeepPicture` vs `member_names`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:317` (`last_patch_json`)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:444-478` (`measure_batch` insert-before-validate)
  - `CalcForms/crates/calcforms-calcvba-adapter/src/surface.rs:585-599` (`milli_pt`, `milli_pt_i32`)

- **Minimal Fix:**
  Add `"KeepPicture".into()` to `SurfaceDispatch::member_names()`; build and validate all `OxMeasureResult` records (rejecting non-finite metrics in `milli_pt`) *before* inserting `runs` into `state.text_runs`; and only update `state.last_patch_json` when profiling/diagnostics are enabled or after `scene` presence is verified.

---

### [LOW] `OxRuntime::perform_query_close` and `close_form` Silently Coerce Unexpected `Variant` Return Types (`CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:565-594`)

- **Failure Mechanism:**
  - `OxRuntime::perform_query_close` (`runtime.rs:565-574`) reads the VBA return value with `.as_i16().unwrap_or(0)`. If an authored form class implements `PerformQueryClose` returning a `Long` (`i32`, e.g., `1`) or `Boolean` (`True`) instead of `Integer` (`i16`), `.as_i16()` returns `None` and `.unwrap_or(0)` **silently discards the close veto**, allowing the form to unload against the handler's intent.
  - Similarly, `OxRuntime::close_form` (`runtime.rs:578-587`) reads `Unload`'s return value with `.as_bool().unwrap_or(false)`, silently masking a non-boolean return instead of propagating a contract error.

- **Code Reference:**
  - `CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:565-594` (`perform_query_close`, `close_form`)

- **Minimal Fix:**
  Accept `i16` / `i32` / `bool` (matching `i32_arg` coercion in `surface.rs:782-787`) or return `Err(...)` on unexpected `Variant` types instead of silently defaulting to `0`/`false`.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`TextShaper` Implementations (`calcforms-pal-win`, `calcforms-pal-web`, `DnaCalc/crates/calc-form-drawing`, `DnaCalc/crates/calc-form-pane`):**
   - `SurfaceDispatch::measure_text` and `measure_batch` (`surface.rs:369, 433`) pass arbitrary VBA-supplied `font_id: u32`, `size_milli_pt: u32`, and `caption: &str` directly to `SharedShaper::shape_with_font_rounding` **without** bounds-checking `font_id` against loaded faces or capping `size_milli_pt`/caption length, and **assume `TextShaper::shape` never panics** and always returns finite metrics. (Pass 1 flagged `GdiClassicShaper::shape_with_font_rounding` in `calcforms-pal-win/src/text.rs:431` as having `assert_eq!(key.font, self.font_id)` — Pass 3 should confirm this reachable panic chain from untrusted VBA!)
   - `SurfaceDispatch` assumes `TextShaper::shape_with_font_rounding` incorporates `FontEmRounding` into the returned `TextRun.id` (via `TextKey.device_em_pixels`) whenever rounding changes glyphs/metrics; otherwise calling `MeasureBatch` with the same `(font_id, size_milli_pt, caption)` under `rounding = 0` and `rounding = 1` will collide in `store_run` (`surface.rs:640`, panicking in debug builds or overwriting in release builds).
2. **`Scene` Consumers / Backends (`calcforms-pal-win`, `calcforms-pal-web`, `DnaCalc/crates/calc-form-pane`, `DnaCalc/crates/calc-form-drawing`):**
   - `calcforms-pal` assumes downstream `PrimSink` implementations tolerate arbitrary `Prim` coordinates, `TextRunId`s missing from `Scene.text` (skipped by `project_text_runs` at `surface.rs:577`), `ImageHandle`s missing from `Picture::of`, and unbalanced/deep transform/clip stacks if `render_node` is given deep trees.
   - `DnaCalc/crates/calc-vba/src/calcforms.rs` and `DnaCalc/apps/dna-forms/src/runtime.rs` share `SurfaceFactory` and process-global `PICTURES` / `FACES` caches across forms and workbooks; Pass 3 must verify whether `DnaCalc`'s thread-local `SURFACE` / `WINDOWS` / `RefCell` state (`calc-vba/src/calcforms.rs:50-64`) can be re-entered during `SurfaceDispatch` or `CalcForms.Pump` callbacks (e.g., modal nesting, `DoEvents`, `Class_Terminate`).
3. **`CalcVBA` Engine / Host / HAL Contracts (`calcvba-engine`, `calcvba-vm3`, `calcvba-host`, `calcvba-hal`):**
   - `FormSession` (`session.rs:151, 205`) assumes `calcvba_hal::wait::request()` only sets a thread-local flag and does **not** switch stacks / yield until after `Pump::invoke` / `Pump::ask` returns `Err(...)` and drops its `MutexGuard<'_, Waiting>`. If any future HAL/JIT implementation parks synchronously *inside* `wait::request()`, `Pump`'s `Mutex` would be held across coroutine suspension → immediate deadlock on `FormSession::input`/`answer`/`cancel`.
   - `FormSession::new` (`session.rs:368-379`) loads build-time precompiled `library_image()` into `calcvba-host::Module::load_project_with_compiled_references` on `Backend::Interpreter`; assumes `DnaCalc`'s Cargo graph never resolves two different `CalcVBA` revisions between `build.rs` and runtime.
   - `OxRuntime` (`runtime.rs:702-714`) assumes `ProjectRuntimeSession::release_class_instance` and `drain_object_terminations` are safe to call on the owning thread and do not panic; Pass 3 should verify `calcvba-engine`'s `RuntimeObjectOwner::enter()` and `Vm3::maybe_drain()` under reentrant event sinks and `SessionBackend::JitBusy`.
4. **VBA Library Wire Contract (`CalcForms/vba/calcforms/`):**
   - `surface.rs:601-613, 677-688` hardcodes exact positional field indices (`0..=4` for `OxMeasureRequest`, `0..=5` for `OxMeasureResult`) assuming lockstep layout parity with `vba/calcforms/CalcFormsModel.bas`.
   - `session.rs:95-110, 460-474` and `WorkbookFormLifetime.vba:452-540` assume tab-delimited `NextInput` wire syntax (`mouse\t...`, `key\t...`, `char\t...`, `call\t...`) and assume `Pump.Changed` returning `Empty` suppresses `Pump.Described` (which `session.rs`'s `Pump` does not implement).
