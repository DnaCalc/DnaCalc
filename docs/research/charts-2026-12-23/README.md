# How Excel draws charts whose file leaves things out

Excel 16.0.20625, 2026-12-23, for the eight questions of dc-zjsg.6. The charts are our own: `make-charts.py` and
`make-charts-more.py` write them part by part, so what a chart does not state is absent from the file. Excel opened them, exported
each as a picture and gave the values in `series.tsv` and `axes.tsv` (marker style -4105 is automatic, -4142 none). Names such as 1a are the charts'.

1. **Automatic markers.** A line series without `c:marker` has markers whether the plot's `c:marker` is 1, 0 or absent (1a, 1b, 1d); so does a
   scatter series (1c). Only `c:symbol val="none"` in the series takes them away. Order: diamond, square, triangle, X, star, circle, plus,
   short dash, long dash, then the diamond again. The size follows the line's width: 6, 7, 9 and 12 for lines of 1.5, 2.25, 3 and 4.72 pt.
2. **No `c:smooth` means smooth**, in line and scatter charts, whatever `c:scatterStyle` says (2a to 2c). A straight line needs `c:smooth val="0"`.
3. **A deleted X axis.** A scatter alone keeps its X values and an automatic scale, here 0 to 10; the labels are just gone (3a). With two pairs of axes and the
   second X deleted, the second series runs along the first X axis, whose scale then covers both (3d: 0 to 50). With the second X shown,
   each has its own (3e: 0 to 10 and 0 to 50). Next to columns, a scatter runs along the category axis: X = 1 is the middle of the first
   category, and the axis grows to 9 categories for X = 9 (3c).
4. **Two plots of one kind:** the one on the secondary axes lies on top, for columns, lines and areas (4a to 4c), also when the file has it first (tried with areas).
5. **A deleted axis keeps its gridlines**, major and minor (5a).
6. **Default widths come from the theme**: a series line is three times the first width in `a:lnStyleLst`, gridlines are once that width. So 2.25 pt
   and 0.75 pt with 9525, 1.5 and 0.5 with 6350, 3 and 1 when the workbook has no theme part. The second and third widths don't matter. Major gridlines are black; minor ones are BCBCBC without a theme part and B7B7B7 with
   the theme of chart-looks.xlsx.
7. **100% stacked with 4 and -4 in one category.** Columns and bars: axis -60% to 100%, unit 20%, the category's bars reach 50% and -50% (7a, 7b). Lines and areas:
   0% to 100%, unit 10%, the second series at 0% there (7c, 7d). All positive: 0% to 100%, unit 10% (7e).
8. **A chart sheet without `zoomToFit`** is shown at its own zoom, 100% here, at the size of its paper. With `zoomToFit` Excel set the zoom to 97% for a
   window 667.5 pt wide and a chart 682 pt wide: the page fits the window and keeps its proportions; it is not stretched to fill it.

Also seen, not asked:

- **No `c:varyColors` means 1**: a single series has a color per point, and the legend lists the points (5a, 6a, 6b, 9b). With 0 it has one color (9a, 9c).
- **No `c:invertIfNegative` means 1**: a negative column or bar is white with a black edge (7a, 7b, 9b). With 0 it keeps its color (9c).
- **No `c:roundedCorners` means rounded corners** of the chart area.

Not tried: chart styles other than the default, other themes' colors, and charts in a window rather than exported.

## Second set: rings, error bars, colors (dc-zjsg.6, seven questions)

`make-charts-rings.py` writes these charts (r2a to r7c); the first point is `chart-rings.xlsx`.

1. **chart-rings.xlsx.** A pie with one slice at `explosion` 25 is not made smaller: its radius stays half the plot area, here 71 pt, and the slice moves out by 25% of that
   radius, past the plot area's edge. (A series with every slice moved out was not tried.) Rings of a doughnut are equally wide: with two rings and `holeSize` 40 the hole has 40% of the outer radius and each ring 30%.
2. **A doughnut without `c:holeSize` has no hole** (0): one ring is a full pie, of two rings the inner is a disc with half the radius.
3. **Error bars on stacked columns.** 5%: 5% of the series' own value, standing at the top of its part. One standard deviation: the same bar in every category, centred on the
   mean of the *stacked* heights up to that series, and as long as the sample standard deviation of those heights, not of the series' own values
   (third series: heights 18, 33, 30, 45, 42 give 33.6 ± 10.7). Clustered columns: mean and deviation of the series itself. The value axis makes room for the bars (45 plus 20% of 18 gives an axis to 60).
4. **Series colors depend on how many series there are.** Three series have the plain accents. Six are all darker: 115472 CE632B 155E1F 0C8BBC 8D2582 449328. With seven these six stay and the
   seventh is a lighter first accent, 8599AA. With twelve the first six are darker still (0F4E6A C05C27 13571C 0A82B0 832279 3F8924) and the second six are plain.
   This fits, with n series and round r = 0, 1, ... of six: s = 1.4 (r + 1) / (floor(n / 6) + 2) - 0.7; s < 0 is a shade of 1 + s, s > 0 a tint of 1 - s, in linear RGB. Tried with 3, 6, 7 and 12 series.
5. **`c:marker` with a symbol and no `c:size`: 5.** An axis without `c:majorTickMark` and `c:minorTickMark` has crosses for both, minor ones included.
6. **`tickLblPos` high** puts the labels at the far side: a category axis' above the plot, a value axis' to its right (columns); for bars the values above, the categories to the right.
7. **Bars with a line on the second axes:** the line's categories run from left to right, its values on the axis at the right, as in any line chart; the bars stay horizontal.
   **A doughnut with a pie:** both have the full size and lie in the file's order. Doughnut first: the pie hides it. Pie first: the pie shows through the doughnut's hole. The slices have a color each, and the legend lists the two series, not the slices.

## Which program wrote the file decides the defaults (dc-zjsg.6)

Eight files with the same five charts, differing only in docProps/app.xml or `c:lang`. Excel drew them in exactly two ways; within each way the pictures are the same byte for byte.

- **Excel 2007's way:** Application "Microsoft Excel" with AppVersion 12.0000 or 3.1.
- **The schema's way:** AppVersion 14.0300, 15.0300 and 16.0300; no app.xml, with or without `c:lang`; and AppVersion 12.0000 when Application is another name ("Other").

So it takes both: the name "Microsoft Excel" and a version up to 12. Versions between 12 and 14.03 were not tried.

| What the chart leaves out | Excel 2007's way | the schema's way |
| --- | --- | --- |
| `c:smooth` (lines, scatter) | straight | smooth |
| automatic markers | yes | yes |
| `c:varyColors` | one color per series, legend lists series (also in a doughnut) | a color per point, legend lists the points (one series, or a doughnut) |
| `c:invertIfNegative` | keeps its color | white with a black edge |
| `c:delete` of an axis | axis shown | **axis gone**, its gridlines stay |
| tick marks | major outside, no minor | crosses, both (see above) |
| `c:overlay` of title and legend | room is made for them | they lie over the plot |
| `c:dispBlanksAs` | gap | **zero**: the line goes down to 0, with a marker there |
| `c:roundedCorners` | square | round |
| axis and major gridlines | gray 898989 | black |
| minor gridlines | gray BCBCBC | gray BCBCBC |
| `c:holeSize` | no hole | no hole |

Title: 18 pt and not bold in both. In chart-rings.xlsx the title is 18 pt bold; its paragraph has an empty `a:defRPr`, which these files do not have. That is the likely reason, not tested by itself.
