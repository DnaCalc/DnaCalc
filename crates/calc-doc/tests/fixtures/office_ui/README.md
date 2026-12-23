# Ribbon settings files written by Excel (dc-8fl4w)

Excel 16.0.20625, English, 23 December 2026, through File > Options > Customize Ribbon. They hold only what was
made for this test: no person's own settings.

| File | What it is |
|---|---|
| excel-changed.officeUI | Excel.officeUI after OK: Borders and Calculate Now added to the toolbar, "Own tab" with "Own group" (Calculate Now renamed to Recalculate, Center, Conditional Formatting), Insert renamed to "Put in", Draw unticked |
| excel-exported.exportedUI | the same settings by Import/Export > Export all customizations |
| edited-as-text.exportedUI | the export with two labels changed as text: "Our tab", "Work it out" |
| excel-after-import.officeUI | Excel.officeUI after Reset, then Import of the edited file and OK |
| excel-stored-ours.officeUI | Excel.officeUI after Reset, then Import of the file DNA Calc's WriteCustomization wrote from the export (the host test `dc_8fl4w__excels_own_export_is_said_changed_and_written_in_both_formats` writes it) and OK |

Seen in them: an export begins with `<mso:cmd app="Excel" dt="1" />` before the document element, and is
otherwise the settings file byte for byte. What Excel stored after the import is the imported file without
that element.
Excel took the file DNA Calc wrote with only its usual question, and stored it without the command element,
byte for byte. Seen in Excel's window after that import: the tab's name, Insert's new name and Spelling on the
toolbar. The renamed control and Bold in the own group are in the stored file; nobody saw them drawn.
