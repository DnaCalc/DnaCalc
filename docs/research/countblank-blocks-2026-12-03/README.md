# COUNTBLANK 16-row blocks: Excel 16.0.20625 measurements (dc-xeaub, ww33, 2026-12-03)

Each scenario sheet has A1 and A5000 set. Numbers in answers.txt are `COUNTBLANK(S!A1:C<n>) - (3n - COUNTA(S!A1:C<n>))`, the over-count, after CalculateFull.
Rows 17k+1..17k+16 style blocks: block 1-16, 17-32, ..., 401-416, 417-432 ... (16 rows each, starting at row 1).

What the numbers say:
1. Untouched sheet: a range A1:C<n> that ends inside an empty block counts the rest of that block as blank in full: n=401 -> +45, 402 -> +42, 403 -> +39, 415 -> +3, 416 -> 0 (block end), 417 -> +45 (next block).
2. A block that was touched has no over-count, whatever touched it: set then ClearContents, Clear, Delete (shift up), a fill colour only, a row height only, a number format only (S1-S6). A value assigned as '' stores nothing and touches nothing (S14).
3. Touch memory is not saved: after SaveAs, Close and Open, set-then-clear (S1, S2) gives the over-count again; fill-only and row-height-only (S4, S5) are still touched (they are stored in the file).
4. Insert/delete rows or columns (S7-S10, S15): memory stays at the old block (rows 401-416 still exact after Insert row 100, Delete row 100, Insert column, Delete entire row 402). Inserting 16 rows at the top (S10) leaves 401-416 exact and makes 417 exact too (the shifted block and the old one both count as touched).
5. Copy of A1:C3 to A802 touches the destination block (801-816 exact) and nothing else (S11). Sort of A1:C500 and FillDown A1:A600 touch every block they cover (S12, S13: 399, 401-417 exact, 799+ untouched).
Open: what exactly the touched set is under Insert row when the inserted row lands inside a block (S7 gives the same answer as S1, so it cannot tell a moved memory from a kept one).
