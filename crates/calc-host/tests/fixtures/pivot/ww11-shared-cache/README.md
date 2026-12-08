# ww11 shared cache: two pivots of one cache, one loses every field (Excel 16.0.20625, 2026-11-24)

Windows round ww11 (lane pt3's request for dc-8wp.16), owned hidden Excel on a private desktop (guard: 0 windows on
the owner's desktop). The job built sheet `Source` A1:E13 (Region, Product, Month, Amount, Units; 12 rows) and,
from one cache over `Source!R1C1:R13C5`, `LeftPivot` at `Pivots!A3` (Region on the rows, `Sum of Amount`) and
`RightPivot` at `Pivots!J3` (Product and Month on the rows, `Sum of Units`), both tabular. It saved the workbook
(`before.xlsx` here, byte for byte), deleted Source column D (Amount) and then column A (Region), refreshed
LeftPivot and RightPivot, saved and reopened.

- `before.xlsx`: Excel's save before the deletes (sha256 180abb16fa4d8060be839f98783fa9be101140a93bb09913aa9ec31fa180103f).
- `cells.tsv`: every non-empty cell of each pivot's TableRange2 at each stage (`shared-cache-before`,
  `shared-cache-after-delete`, `shared-cache-after-refresh`, `reopened`), numbers as binary64 bits; a stage whose
  range holds no value has one `-` line. Written from the job's `result.json`
  (sha256 13ed4566ff517fd56b348d358c712e517479935d0b5600e793a1378fa11a2a27).

What Excel does: the deletes alone change no pivot cell; the cache source becomes `Source!R1C1:R13C3`. After the
refreshes LeftPivot, whose fields Region and Amount both went, is the empty pivot frame `A3:C20` with no value,
and RightPivot keeps Product, Month and `Sum of Units` at `J3:L13` with the same values. The reopened file has the
same two ranges.

Raw run: the ww11 transfer, `pt3/shared-cache/` (job.ps1, result.json, guard.json, shared-before.xlsx,
shared-after.xlsx); on this host `~/codex-runs/eb29/pivot-style/ww11/pt3/`.
