# Answers to p2-15-calcforms-backends

The review's report: [p2-15-calcforms-backends.md](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md). The numbers count its findings from the top.

## 15-01 Exponential Storage Traversal DoS in `designer::names`, Unbounded MultiPage `pages` OOM, and 32-bit `usize` Overflow in `page_ids`

Review: high, [line 30](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L30). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Containers that name each other, or one storage several times, are read once, and a page number is worked out with a check.

## 15-02 VBA Source Code Injection via Unvalidated Identifiers/Values & Multi-Pass Template Placeholder Corruption

Review: high, [line 48](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L48). **True in part; that part is repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Form names came through a check of VBA's own already, so none of them could hold code. The generated class now checks every name, number and property itself, and the form's texts go in last, so a caption that looks like a place to fill in stays a caption.

Test: `a_caption_and_names_from_a_file_stay_what_they_are`.

## 15-03 Release-Mode `assert_eq!` Panic in `GdiClassicShaper` (and Debug Panic in `AbGlyphShaper`) on Any Non-Default `FontId`

Review: high, [line 73](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L73). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Another face than the loaded one is measured with the loaded one, as it is drawn. Loading DirectWrite's objects for each call stays: this shaper serves CalcForms' own window, and DNA Calc draws forms in its page.

## 15-04 `.expect()` Panic on >16M-Pixel Glyph Masks, Signed Integer Overflow, Unclamped Underline DoS Loop, and DirectWrite Per-Call Resource Churn

Review: high, [line 90](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L90). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Text that is too large for a picture of its letters goes to the outline rasterizer, sums stop at their ends, and an underline is cut to the surface.

## 15-05 Unchecked `controls[parent].pages[page]` Indexing Panics in `office.rs` & Intra-MultiPage Duplicate Name Bypass in `designer.rs`

Review: high, [line 113](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L113). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

A parent or page that is not there is an error, and so are two controls of one name, on one page or on several.

## 15-06 Heuristic VBA Declaration/Procedure Splitter & Event-Handler Scanner Miscompile Valid Forms

Review: medium, [line 132](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L132). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

The splitter reads declarations, attributes and comments as VBA does, and it finds a procedure by its name also where `Static`, `Friend` or a line's number stand before it.

## 15-07 Web PAL Panics, $O(n^2)$ `measure_text` Browser Freeze, Zero-Scale `inf` Corruption, and Silent Visual Drops

Review: medium, [line 149](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L149). **True in part; that part is repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

Without a canvas letters are measured by a rule and nothing stops. A long text is measured in parts of at most 256 letters. A folded canvas has no size and is not drawn. Several canvases in one page still share the one that measures, which gives the same widths.

## 15-08 `calcforms-bootstrap` Pointer-Scale Division-by-Zero / `f64::EPSILON` Blowup, Unrepainted `Activate`/`Deactivate`, and Error Overwrite

Review: medium, [line 171](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L171). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

A window without a size is skipped, a form is drawn again after it is activated or deactivated, and the first failure is the one that is reported.

## 15-09 `designer::rewritten` Writes Unreadable MS-OFORMS Records on Invalid Font/Place Inputs & Unescaped Font Names in `SheetState`

Review: medium, [line 190](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L190). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

A font size or place that the format can't hold is refused, and names are written as VBA texts.

## 15-10 `window.rs` Unchecked `buffer[span]` Damage-Slice Indexing & `headless-runner` Silent Type/Error Swallowing and Action Loss on `drain`

Review: low, [line 209](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L209). **Repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

The damaged part is cut to the buffer, an answer of another type is an error, and what follows a failed action stays in the script.

## 15-11 `build.rs` Directory-Only `rerun-if-changed` Can Embed Stale `library.image` / `extra.image` Bytecode

Review: low, [line 228](../2026-12-25-baseline-review/pass2/p2-15-calcforms-backends.md#L228). **Not a fault.**

Cargo looks at every file in a folder that a build script names, not only at the folder itself. A changed `.cls` runs the script again.
