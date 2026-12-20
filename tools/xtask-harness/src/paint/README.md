# Excel sheet painting comparison

`cargo xtask app paint-compare classic-preview --out DIR` builds the app, generates the four authored
inputs through the existing fixture writer, captures Excel at 100/75/150%, closes its owned
process, and captures both DOM and Canvas in headless Chrome through the app's upload route.
Use `--bundle DIR`, `--workbook FILE`, `--zooms 100` or `--excel EXE` to select existing inputs.
`--normal-font "Arial,10"` changes Normal in generated inputs; imported workbooks keep their font.
`--locale en-ZA` sets the headless browser's language before the worker opens a workbook.
The capture records its actual language; Excel's regional context is recorded independently.
Chrome is the default. If ChromeDriver reports a Chrome version mismatch, the command prints the
required ChromeDriver major version and tries Firefox with geckodriver for the browser captures.
Set `--browser chromium` or `--browser firefox` to select a specific browser. Optional WebView2
captures use ChromeDriver. Firefox needs the reference display scale and rejects a different scale
without resampling.
`--sheet-height 734` keeps the same visible sheet area when application controls occupy more
space. The command checks the actual CSS viewport and sheet height. Original reference bounds
still determine which cells can be compared; the requested height is recorded with the inputs.
Live comparison requires Excel, a browser with its driver, and Python with Pillow and NumPy.
`DNACALC_PAINT_PYTHON` selects an installed interpreter; the default is `python` on PATH.
The fifth authored input, `everyday`, holds merged blocks (horizontal, vertical, numeric), numbers in
narrow columns (`####`, General narrowed to the column), wrapped text without a stored row height, left, right and
centred overflow, and a stored range selection. `--zooms` takes 25 to 200 in any order; a reference whose grid
cannot be calibrated (a zoom that pushes the last column out of Excel's window) is listed under
`uncalibrated_references` and `uncompared_captures` in `comparison.json` and never counted as a pass.

`--reference DIR` reuses Excel images without launching Excel and supports browser replay on Linux.
Workbook hashes, sheets, zooms and device scales must match. `py tools/xtask-harness/src/paint/compare.py SOURCE --out REPORT`
regenerates the report alone from retained original captures. It opens no apps. Earlier reports
stay intact when a separate output directory is supplied. Reference and input hashes are checked.

`comparison.json` and `comparison.html` report each cell's geometry, display text, text ink box,
relative baseline, alignment, visible clipping/overflow envelope, line count, border position,
thickness, joins and dashes, fill and text colour classes, pattern periods and visible selection.
Every category gives pass, fail, measured and unmeasured/not-applicable counts. A cell may fail
several checks. The viewer sorts by failed checks and never by pixel difference rate.
Display text retains its value provenance; a literal or cached value is not a calculation pass.

`gdi-advances.ps1 -Out FILE` rewrites `apps/dna-calc/src/grid/gdi-advances.bin`, the whole-pixel
GDI advances of printable ASCII that both painters place Western text with. It reads installed
fonts and opens no application.

Ink boxes use core foreground pixels with a one-pixel edge tolerance. Baseline displacement
is estimated by vertically registering ink-row profiles for identical text and matching visible
line counts, with zero displacement allowed. The strongest match needs similarity at least
0.85 and a lead of at least 0.03 over the next candidate; these establish confidence in the
offset, not a pixel-equivalence score. Ink-bottom deltas remain diagnostic because a descender
fringe can move them alone. This is not Excel's unexposed absolute font baseline. Clipped lines
and ambiguous registrations do not supply baselines. Alignment allows
one pixel. Clipping/overflow compares visible extents over the input's empty neighbours,
independently of the planned text rectangle, and allows two pixels of width difference. This
is not OCR glyph identity. Line counts use ink bands; their characters are not OCR verified.
Patterns and rotated text whose foreground cannot be separated remain unmeasured. Underlines
and strike-through do not supply baseline measurements. Colour classes group dark ink, neutrals
and broad hues; they do not require identical antialiasing or RGB fringes.

Border positions, widths and dash lengths come from strips across physical cell boundaries.
Pen samples use a 16-channel-unit colour tolerance so nearby ClearType fringes do not become
extra border bands. Text retains its wider foreground tolerance. Dash and gap samples exclude
only runs that touch a strip's limits; a complete first or last interior gap remains measured.
Missing complete lengths remain unmeasured, while a solid line replacing visible gaps fails.
Joins compare occupied quadrants at the original corners. All tolerances and original
observations are retained. Selection requires visible reference edges; an inactive Excel
capture without an outline establishes no selection-focus parity. Hidden bands, partial cells
and missing raster calibration remain explicitly outside the measured area. Source coverage
records Normal font, DPI, zoom, merges, freeze state and scroll; missing coverage is not a pass.
Exact and above-16/64 pixel differences and original crops remain as coarse regression
observations. They do not determine cell results, ordering or whether a change is an improvement.

`py tools/xtask-harness/src/paint/compare.py --self-test` exercises the same measurement functions
on known damaged images: erased/wrong-colour ink, a displaced baseline, lost overflow, changed
line breaks/fill, border displacement/thickness, broken joins/dashes, pattern period and missing
selection edges. Antialiasing fringes leave the cell result unchanged. The native harness test
runs these controls without Excel or a browser.

Excel runs on a newly created, owned Windows desktop. The desktop is never switched onto the
owner's screen. The worker verifies its desktop name before any window work, starts Excel
explicitly with `/x`, and records its PID and process start time before COM discovery. It uses
PrintWindow on the verified owned window; there is no screen-copy, input, focus or foreground
fallback. The earlier wall-clock restriction and shared desktop lock are no longer needed:
window operations cannot reach the owner's desktop. A per-worker lease still terminates only
its owned Excel PID/start-time tuple if a step stalls, and `excel-session.json` records launches
and cleanup. Security settings, Excel registrations and other Excel processes are untouched.

The default four inputs measure Calibri 11 Normal at 96 DPI, the requested text/style cases
and unscrolled frozen panes. Other Normal fonts, automatic heights, merged inputs and scrolled
freeze panes require their own recorded captures. `--desktop EXE` adds the desktop: the same two painters inside the WebView2 of `dna-calc-desktop --app`, with
the native workbook worker behind the page, as `desktop-dom` and `desktop-canvas` captures (the app is
started and stopped by the command). chromedriver refuses WebView2's `Edg/` product string, so a proxy in
front of the app's DevTools port rewrites that one field of `/json/version`; every other byte is relayed.
The record's `desktop` entry names the executable, its hash and this substitution. Run the whole command on
a private desktop (`tools/excel-session/on-private-desktop.ps1`) to keep the window off the owner's.

Regional overrides can be passed with `--decimal-separator` and `--thousands-separator`.
These use the application URL settings, copied to its workbook worker; the capture records them.
Use the recorded Excel separators when the reference has host overrides that differ from browser defaults.

Drawing objects (dc-tqul7): the Excel worker also lists each sheet shape (`Shape.Left/Top/Width/Height` in points, turn,
flips, fill and outline colour and weight) and the page capture lists each `[data-dnacalc=shape]` element (client
rectangle, CSS size, turn). `comparison.json` gives per capture `shapes` and `shape_summary`, and the report prints
`PARITY shape_*` lines: `frame` (unrotated frame, 2 px), `rotation` (0.5 degree; flipped shapes unmeasured), `fill_box` and
`outline_box` (bounding box of the colour Excel reports, measured in both rasters inside the object's extent plus a
margin, 2 px per edge at 100%), `picture_box` (the non-white, non-grid content box of a picture). A gradient, a transparent
fill, a hairline outline or a fill equal to its outline is unmeasured, never a pass; an object DNA Calc did not draw fails.
Objects are matched by name; a group is one object by its top-level name.
