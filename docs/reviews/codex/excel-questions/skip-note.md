# Does Skip Blanks keep a note and an internal link?

**Waiting for Excel · 2026-12-30**

On a new worksheet named Data, leave A2 untouched. Give B2 the text `Invoice`, an internal hyperlink to `Data!F8` and an ordinary note `Approved by Pat` (not a threaded comment). Copy A2 to B2 using Paste Special, All, Skip Blanks. Is the note still there? Does the link still go to F8? Check before and after saving and reopening. Please record the Excel build.

The same test in the VBA Immediate window with Data active, starting on a fresh sheet:

```vb
ActiveSheet.Hyperlinks.Add Range("B2"), "", "Data!F8", , "Invoice"
Range("B2").AddComment "Approved by Pat"
? IsEmpty(Range("A2").Value2), Range("B2").Value2, ActiveSheet.Comments.Count, ActiveSheet.Hyperlinks.Count
Range("A2").Copy
Range("B2").PasteSpecial Paste:=xlPasteAll, SkipBlanks:=True
? Range("B2").Value2, ActiveSheet.Comments.Count, ActiveSheet.Hyperlinks.Count
```

Repeat with 7 in A1 and 20 in B1. Copy A1:A2 and paste at B1. Then try Values instead of All, starting again with both attachments. Reading B1 distinguishes a completed paste from a no-op.

**Prediction:** B1 becomes 7 in the two-row test. B2 keeps `Invoice`, one note and one link throughout. [Range.PasteSpecial](https://learn.microsoft.com/en-us/office/vba/api/excel.range.pastespecial#parameters) says blank cells are not pasted. [Paste options](https://support.microsoft.com/en-us/office/paste-options-8ea795b0-87cd-46af-9b59-ed4d8b1669ad) specifically mentions preserving values. [The recorded fill test](../../../../docs/plan/windows-evidence/ww23/e/probe.ps1#L134-L139) checks [a colour](../../../../docs/plan/windows-evidence/ww23/e/observations.jsonl#L20), not notes or links.

DNA Calc `b0b87f6fe` kept `Invoice` but **both counts fell from 1 to 0** with All. The saved worksheet had neither attachment. Both VBA engines and the Classic workbook port showed the loss even with a single empty source cell. Values, Formulas and copying only A1 kept both. No defect counted pending the Excel answer.
