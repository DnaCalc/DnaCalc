"""A workbook without a title is not saved, and a new sheet starts with one. SaveCheck.xll beside this file loads it."""
import xloil as xlo


def before_save(workbook_name, save_as_dialog, cancel):
    first = next(iter(xlo.workbooks[workbook_name].worksheets))
    if first["A1"].value is None:
        first["B1"] = "Write a title in A1, then save"
        cancel.value = True


def new_sheet(workbook_name, sheet_name):
    xlo.workbooks[workbook_name][sheet_name]["A1"] = f"Title of {sheet_name}"


xlo.event.WorkbookBeforeSave += before_save
xlo.event.WorkbookNewSheet += new_sheet
