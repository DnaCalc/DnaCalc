# Answers to p2-14-calcforms-pal-runtime

The review's report: [p2-14-calcforms-pal-runtime.md](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md). The numbers count its findings from the top.

## 14-01 Unbounded Cycle Recursion & Exponential DAG DoS in `Scene::apply_patch`, `absolute_transform`, and `render_node`

Review: high, [line 22](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L22). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Nodes are painted 200 levels deep, and one frame visits as many nodes as the scene has at most. A scene that holds itself ends.

Test: `a_scene_whose_nodes_hold_each_other_ends_and_draws`.

## 14-02 Unbounded Process-Global `PICTURES` Cache Leak, Cross-Session Exposure, Silent 53-bit FNV-1a Collisions, and `keep_svg` Size Aliasing

Review: high, [line 46](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L46). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Pictures are kept up to 512 MB (128 MB in a page), and the one that was not used for the longest goes first. A picture is compared byte by byte with one of the same number, and an SVG's size is part of what it is.

## 14-03 Unbounded Memory Leak & $O(T^2)$ Per-Frame Snapshot Cloning in `SurfaceState` + `debug_assert!`-Only TextRun Collision Check

Review: high, [line 67](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L67). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Shaped text is kept up to 2,000,000 glyphs, and the record of calls for tests up to 4,096. Two texts under one number are told apart in every build.

## 14-04 `HeadlessSink` Integer Overflow/OOM, `NaN`-to-Full-Viewport Corruption, and 4.29B-Iteration Line-Stroke CPU DoS

Review: high, [line 89](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L89). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

A rectangle with a coordinate that is no number is empty, a headless picture has at most 2^30 bytes, and a line is cut to the picture before it is drawn.

Test: `a_rectangle_without_a_number_is_empty`.

## 14-05 `OxRuntime::drop` Executes Arbitrary VBA `Class_Terminate` During Panic Unwinding (Double-Panic Abort & Unbounded Destructor Hang)

Review: high, [line 120](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L120). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

While a panic goes through, the forms' own code is no longer run.

## 14-06 PNG 32-bit IHDR Dimension Truncation & Header Validation Bugs in `picture::measure`

Review: medium, [line 141](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L141). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

The sizes of a PNG are read as 32-bit numbers, and each header is checked before it is measured. A test in `picture.rs` has the sizes.

## 14-07 Wasm32 `Instant::now()` Panic Hazard & `HostPolicy`-Bypassing `std::env::var_os()` in Portable `surface.rs`

Review: medium, [line 176](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L176). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

The clock and the environment are asked only where the platform has them.

## 14-08 `FormSession` Parked-Macro State Desynchronization on Re-start, Errors, Prompt Mismatches, `read()`, and Modal Nesting

Review: medium, [line 193](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L193). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Starting something while a macro waits is refused, and every way out of a macro leaves both sides with the same state. A test in `modal_form.rs` starts a second macro while one waits.

## 14-09 Unbounded Process-Global `FACES` Font Registry Leak, $O(N^2)$ Contention, and Non-Deterministic Cross-Session `FontId` Serialization

Review: medium, [line 222](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L222). **True in part; that part is repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

At most 1,024 font names of up to 256 bytes are kept; any further one stands for Tahoma. The numbers hold for one process only, and nothing saves them.

## 14-10 `Scene::apply_patch` Structural & Incremental Damage Inconsistencies (`Reorder`, Container Subtree Damage, Multi-Edit Transform Order, Surface/DPI Changes, Unsorted Deserialization)

Review: medium, [line 239](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L239). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Moving a node to another parent changes both parents. A change of a node with children, of the surface's size or of its resolution damages all that it covered before and covers now, and a scene that is read is put in order.

## 14-11 `SurfaceDispatch::member_names()` Omits `"KeepPicture"` & `MeasureBatch` Partial State Pollution / `milli_pt` Non-Finite Handling

Review: low, [line 264](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L264). **True in part; that part is repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

`KeepPicture` is in the list of names, and a batch that fails leaves nothing behind. A width that is no finite number stays as it is: it comes only from our own fonts.

## 14-12 `OxRuntime::perform_query_close` and `close_form` Silently Coerce Unexpected `Variant` Return Types

Review: low, [line 283](../2026-12-25-baseline-review/pass2/p2-14-calcforms-pal-runtime.md#L283). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Any whole number or Boolean is taken for the answer, and anything else is an error.
