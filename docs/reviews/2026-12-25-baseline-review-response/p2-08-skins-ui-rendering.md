# Answers to p2-08-skins-ui-rendering

The review's report: [p2-08-skins-ui-rendering.md](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md). The numbers count its findings from the top.

## 08-01 Sandboxed Office Add-in Iframe Allows Network Data Exfiltration via Self-Navigation

Review: high, [line 21](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L21). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The pages now carry a rule that an add-in's frame may only show our own pages, so its script can't take what it read to another address. The rule is in `index.html`, and the frame page itself also has `base-uri 'none'`.

## 08-02 Terminal Escape / OSC Injection in `dna-terminal` via Unsanitized Workbook Name, Formula Bar, Sheet Tabs & Overlays

Review: high, [line 41](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L41). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The terminal's drawing library drops control characters from all that it draws, so names, tabs and the formula bar were safe. The title of the terminal's window went past that library. Control characters in it are now blanks.

## 08-03 Unbounded `Pixmap` Allocation (Multi-GiB OOM DoS) in Chart Raster Export and Grid PDF/PNG Drawing

Review: high, [line 60](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L60). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

One picture has at most 67 million pixels (256 MiB). A larger chart is refused, and a picture in a PDF gets fewer dots for each inch.

## 08-04 `usvg::Options::default()` in `calc-grid-draw` Retains Default Local-Filesystem `image_href_resolver` for Untrusted Workbook SVGs

Review: high, [line 76](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L76). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A drawing in a workbook can't name files of the computer, in cells or in charts. A picture inside the drawing itself is still shown.

## 08-05 32-Bit Integer Overflow in `calc-glyphs` `Set::read` and Unchecked BBox Allocation in `outline::sample`

Review: high, [line 99](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L99). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A character is at most 2,048 pixels wide or high, and its size is multiplied with a check.

## 08-06 Office Add-in Task Panes Hardcode `FileOrigin::Local`, Bypassing MOTW/Internet Guarded Cap

Review: high, [line 125](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L125). **True in part; that part is repaired.**

An Office Add-in is held to Guarded at most, wherever it came from (`addin_level`), so the word `Local` gave it no more than that.

## 08-07 `surface_settled` Never Drained After `SwitchWorkbook` / `follow_active_workbook()`, Leaking Office Panes & Event Observers

Review: medium, [line 142](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L142). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The panes close with the workbook and stop listening to it. What waited for them is told so at once.

## 08-08 CSS Selector Injection in `dna-kit/src/command_bar.rs` via Unsanitized Workbook Style Names

Review: medium, [line 158](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L158). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All names go into a selector as quoted text.

## 08-09 Infinite Loop / OOM in `calc-grid-draw` Dashed Border Rasterizer (`picture::dash`) and Zero-Division NaN/Inf in PDF Export (`pdf.rs`)

Review: medium, [line 174](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L174). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Dashes need a length above 0, and one line has at most about a million of them. A picture or text without a size is left out of the PDF.

## 08-10 Unbounded Resource Queues, Missing `multi_select` Enforcement, and Unbounded Recursion in `calc-skin-host` & `calc-skin`

Review: medium, [line 192](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L192). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- The choice of one file was already enforced, by the form's own rules (`surface.rs`).
- The bytes of a chosen file have a limit of their own. The person chooses each file, so their number stays free.
- A page can keep at most 256 requests waiting.
- The depth of the parts of a page is bounded by the depth of the XML they come from, 256.

## 08-11 `i16` Coordinate Wrap-Around and Unchecked Texture Allocation in WebGL Grid Painter

Review: medium, [line 209](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L209). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Places past the range stop at its end and no longer come out on the other side. A texture that can't be made is an error.

## 08-12 Unbounded `u64::MAX` Interpreter Budget in `dna-forms` & Leaked Extra Desktop Worker Sessions on `terminate()`

Review: medium, [line 229](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L229). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A call of the forms library ends after 10,000,000,000 steps. For the workbooks of a closed page, see E-09.

## 08-13 `dna-ext-sdk::RenderJob` Synchronous Self-Drop Panic Hazard & Uncancelled Timeout on Early Completion

Review: low, [line 242](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L242). **Not a fault.**

The code that `wasm-bindgen` makes counts a running closure as in use, so one that is dropped during its own call goes after the call. The timer finds the work done and does nothing.

## 08-14 Held Password (`local.secret`) Survives `WorkbookRequest::Hello` Re-initialization on a Reused Connection

Review: low, [line 253](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L253). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A new greeting clears the password.

## 08-15 Unbounded Recursion in `dna-view-notebook` Markdown Renderer

Review: low, [line 265](../2026-12-25-baseline-review/pass2/p2-08-skins-ui-rendering.md#L265). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Parts are read 32 deep. The words of what is deeper stay.

Test: `a_text_of_endless_quotes_keeps_its_words`.
