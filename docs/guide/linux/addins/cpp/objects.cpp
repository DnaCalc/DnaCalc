// Excel's objects in C++, as Visual C++ gives them after #import. The commands and the function are the same source on Windows
// and Linux; docs/architecture/LINUX_ADDINS.md has the command that builds this file.
#ifdef _WIN32
#import "libid:2DF8D04C-5BFA-101B-BDE5-00AA0044DE52" rename("RGB", "OfficeRGB") rename("DocumentProperties", "OfficeDocumentProperties")
#import "libid:0002E157-0000-0000-C000-000000000046"
#import "libid:00020813-0000-0000-C000-000000000046" rename("DialogBox", "ExcelDialogBox") rename("RGB", "ExcelRGB") \
    rename("CopyFile", "ExcelCopyFile") rename("ReplaceText", "ExcelReplaceText") no_dual_interfaces
Excel::_ApplicationPtr DnaCalcApplication();  // yours: the running Excel, from its window or its ribbon
#else
#include "excel_classes.h"
#endif
#include "xlcall.h"
#include <vector>

/// A table with a total, a format, a colour and a chart.
static void fillReport(Excel::_ApplicationPtr app)
{
    Excel::_WorksheetPtr sheet = app->ActiveSheet;
    sheet->Range[L"A1"]->Value2 = L"Item";
    sheet->Range[L"B1"]->Value2 = L"Price";
    const wchar_t* items[] = { L"Tea", L"Coffee", L"Milk" };
    const double prices[] = { 2.5, 4, 1.25 };

    // A block of cells goes at once, in an array as COM has it.
    SAFEARRAYBOUND bounds[] = { { 3, 1 }, { 2, 1 } };
    _variant_t block;
    block.vt = VT_ARRAY | VT_VARIANT;
    block.parray = SafeArrayCreate(VT_VARIANT, 2, bounds);
    for (long row = 1; row <= 3; ++row)
    {
        long at[] = { row, 1 };
        _variant_t item(items[row - 1]), price(prices[row - 1]);
        SafeArrayPutElement(block.parray, at, &item);
        at[1] = 2;
        SafeArrayPutElement(block.parray, at, &price);
    }
    Excel::RangePtr cells = sheet->Range[L"A2"]->Resize[3][2];
    cells->Value2 = block;

    sheet->Range[L"B5"]->Formula = L"=SUM(B2:B4)";
    sheet->Range[L"B2:B5"]->NumberFormat = L"0.00";
    Excel::RangePtr head = sheet->Range[L"A1:B1"];
    head->Font->Bold = VARIANT_TRUE;
    head->Interior->Color = 0x00FFFF;
    cells->Sort(sheet->Range[L"B2"].GetInterfacePtr(), Excel::xlDescending, vtMissing, vtMissing, Excel::xlAscending, vtMissing,
        Excel::xlAscending, Excel::xlNo, vtMissing, vtMissing, Excel::xlSortColumns, Excel::xlPinYin, Excel::xlSortNormal,
        Excel::xlSortNormal, Excel::xlSortNormal);
    // A new chart draws the cells that happen to be selected, so tell it which ones it is for.
    Excel::ShapePtr drawn = sheet->Shapes->AddChart2(201, (long)Excel::xlColumnClustered, 200.0, 10.0, 300.0, 200.0);
    drawn->Chart->SetSourceData(sheet->Range[L"A1:B4"]);
}

/// What the workbook then holds, as one text.
static _bstr_t readReport(Excel::_ApplicationPtr app)
{
    Excel::RangePtr table = Excel::_WorksheetPtr(app->ActiveSheet)->Range[L"A1:B5"];
    _bstr_t told = table->GetAddress(VARIANT_FALSE, VARIANT_FALSE, Excel::xlA1);
    const _variant_t values = table->Value2;
    long rows = 0;
    SafeArrayGetUBound(values.parray, 1, &rows);
    for (long row = 2; row < rows; ++row)
    {
        long at[] = { row, 1 };
        _variant_t item, price;
        SafeArrayGetElement(values.parray, at, &item);
        at[1] = 2;
        SafeArrayGetElement(values.parray, at, &price);
        told += L" " + _bstr_t(item) + L"=" + _bstr_t(price);
    }
    try
    {
        app->Range[L"no such name"]->Select();
    }
    catch (const _com_error& error)
    {
        told += error.Error() == (HRESULT)0x800A03EC ? L" (1004)" : L" (another error)";
    }
    return told;
}

// The macro and the function that Excel sees.

#ifndef EXPORT
#define EXPORT __declspec(dllexport)
#endif

extern "C" EXPORT int __stdcall FILL_REPORT(void)
{
    try
    {
        auto app = DnaCalcApplication();
        fillReport(app);
        app->Range[L"D1"]->Value2 = readReport(app);
        return 1;
    }
    catch (const _com_error& error)  // no exception may leave the add-in
    {
        DnaCalcApplication()->StatusBar = error.Description();
        return 0;
    }
}

/// A worksheet function reads objects too: the formula of a cell.
extern "C" EXPORT LPXLOPER12 __stdcall FORMULA_OF(LPXLOPER12 address)
{
    static XCHAR text[32768];  // the longest text that a cell can hold, with its length in front
    static XLOPER12 answer;
    try
    {
        // The address comes with its length in front, and a worksheet may be called 南: keep every character as it is.
        std::vector<wchar_t> name(address->val.str + 1, address->val.str + 1 + address->val.str[0]);
        name.push_back(0);
        const _bstr_t formula(DnaCalcApplication()->Range[name.data()]->Formula);
        // Part of a formula can be a formula too, with another result: give all of it or none.
        if (formula.length() > 32767) throw _com_error((HRESULT)0x80070057);  // E_INVALIDARG
        text[0] = (XCHAR)formula.length();
        for (int at = 0; at < text[0]; ++at) text[at + 1] = ((const wchar_t*)formula)[at];
        answer.xltype = xltypeStr;
        answer.val.str = text;
    }
    catch (const _com_error&)
    {
        answer.xltype = xltypeErr;
        answer.val.err = xlerrValue;
    }
    return &answer;
}

static void add(LPXLOPER12 xll, const wchar_t* procedure, const wchar_t* types, double kind)
{
    const auto cell = [](const wchar_t* chars, XCHAR (&room)[64])
    {
        XCHAR length = 0;
        while (chars[length]) { room[length + 1] = chars[length]; ++length; }
        room[0] = length;
        XLOPER12 value;
        value.xltype = xltypeStr;
        value.val.str = room;
        return value;
    };
    XCHAR rooms[3][64];
    XLOPER12 name = cell(procedure, rooms[0]), type = cell(types, rooms[1]), arguments = cell(L"", rooms[2]), macro;
    macro.xltype = xltypeNum;
    macro.val.num = kind;
    Excel12(xlfRegister, 0, 6, xll, &name, &type, &name, &arguments, &macro);
}

extern "C" EXPORT int __stdcall xlAutoOpen(void)
{
    XLOPER12 xll;
    if (Excel12(xlGetName, &xll, 0) != xlretSuccess) return 0;
    add(&xll, L"FILL_REPORT", L"J", 2);
    add(&xll, L"FORMULA_OF", L"QQ#", 1);  // # lets it read the workbook
    Excel12(xlFree, 0, 1, &xll);
    return 1;
}
extern "C" EXPORT int __stdcall xlAutoClose(void) { return 1; }
