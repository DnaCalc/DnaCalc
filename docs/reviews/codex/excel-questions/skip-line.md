# Does Skip blanks change a sparkline beside the blank?

Use Excel for Windows. Record the build, region, any prompts, the numbers and the data range shown by **Edit Single Sparkline's Data**. Use a fresh worksheet for each variant.

1. Enter 29, 29, 47 in each of A2:C2, A5:C5 and A6:C6. Put 47 in D2, 17 in D5, 31 in E5 and `=SUM(D5:E5)` in G5. Leave E2 empty. Insert a line sparkline in D2 for A2:C2 and another in D5 for A6:C6. Check that both cells still contain their numbers.
2. Copy D2:E2. Starting at D5, use Paste Special, All, Skip blanks, no operation, no transpose. What are D5, E5, G5 and the range for D5's line? Check after Undo, Redo and reopening the XLSX. Change C5 to 11. Which way does the line go? In another copy change C6 instead.
3. Repeat copying only D2. Also try D2:E2 with 53 in E2, then with E2 empty and Skip blanks off. Does including E2 ever change which row D5 reads?
4. Repeat the first two selections with no initial line in D5, then with a line only in D5. Does the wider selection change whether D5 has a line after Paste?

[DNA Calc results](../skip-line.md)
