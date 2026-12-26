/* What the samples of Excel's SDK do that few other add-ins do (dc-unq82): a command registered with its macro type as a
 * text, a menu on bar 10, a name with an array, EVALUATE of a cell of the active sheet, ALERT of a reference, and a
 * function of Excel 2013. The command Idioms writes what it got to B1:B12, from B8 on of calls that lead nowhere. */
#include "xlcall.h"

static XLOPER12 text(const XCHAR *counted) { XLOPER12 x; x.xltype = xltypeStr; x.val.str = (XCHAR *)counted; return x; }
static XLOPER12 number(double n) { XLOPER12 x; x.xltype = xltypeNum; x.val.num = n; return x; }

static void show(int row, XLOPER12 value) {
    XLOPER12 at;
    at.xltype = xltypeSRef;
    at.val.sref.count = 1;
    at.val.sref.ref.rwFirst = at.val.sref.ref.rwLast = row - 1;
    at.val.sref.ref.colFirst = at.val.sref.ref.colLast = 1;
    Excel12(xlSet, 0, 2, &at, &value);
}

/* A worksheet function that writes a cell and asks for one of the active sheet: Excel says yes to the first and gives
 * #VALUE! for the second. It returns an error number that Excel does not have. */
__declspec(dllexport) LPXLOPER12 WINAPI Nowhere(void) {
    static XLOPER12 back;
    XLOPER12 at, one = number(1), cell = text(L"\003!A1"), got;
    at.xltype = xltypeSRef; at.val.sref.count = 1;
    at.val.sref.ref.rwFirst = at.val.sref.ref.rwLast = 49; at.val.sref.ref.colFirst = at.val.sref.ref.colLast = 1;
    back = number(-1);
    if (Excel12(xlSet, 0, 2, &at, &one) != xlretSuccess) return &back;
    if (Excel12(xlfEvaluate, &got, 1, &cell) != xlretSuccess || got.xltype != xltypeErr || got.val.err != xlerrValue) return &back;
    back.xltype = xltypeErr; back.val.err = 32;
    return &back;
}

__declspec(dllexport) int WINAPI Idioms(void) {
    XLOPER12 name = text(L"\005Foods"), list, items[2], got, read, one = number(1), bar = number(10), menu = text(L"\006Idioms"), entry = text(L"\002Go");
    XLOPER12 cell = text(L"\003!A1"), kind;
    int status;
    items[0] = text(L"\004Bake"); items[1] = text(L"\003Fry");
    list.xltype = xltypeMulti; list.val.array.lparray = items; list.val.array.rows = 2; list.val.array.columns = 1;
    show(1, number(Excel12(xlfSetName, 0, 2, &name, &list)));
    status = Excel12(xlfEvaluate, &got, 1, &name);
    show(2, status == xlretSuccess && got.xltype & xltypeMulti ? got.val.array.lparray[1] : number(-status));
    Excel12(xlFree, 0, 1, &got);
    Excel12(xlfSetName, 0, 1, &name);
    status = Excel12(xlfEvaluate, &got, 1, &cell);
    show(3, number(status == xlretSuccess ? (double)(got.xltype & 0xfff) : -status));
    kind.xltype = xltypeInt; kind.val.w = xltypeStr;
    status = Excel12(xlCoerce, &read, 2, &got, &kind);
    show(4, status == xlretSuccess ? read : number(-status));
    Excel12(xlFree, 0, 1, &read);
    /* Without a window ALERT fails, but not because it was given a cell (xlretInvXloper). */
    show(5, number(Excel12(xlcAlert, 0, 1, &got) == xlretInvXloper));
    Excel12(xlFree, 0, 1, &got);
    status = Excel12(xlfXor, &got, 2, &one, &one);
    show(6, status == xlretSuccess ? got : number(-status));
    status = Excel12(xlfGetBar, &got, 3, &bar, &menu, &entry);
    show(7, status == xlretSuccess ? got : number(-status));
    {
        XLOPER12 wrong, away = text(L"\024[Nobook.xlsx]M!Macro"), test = text(L"\004Test"), skip, off;
        wrong.xltype = xltypeErr; wrong.val.err = xlerrRef; skip.xltype = xltypeMissing; off.xltype = xltypeBool; off.val.xbool = 0;
        show(8, number(Excel12(xlcSelect, 0, 1, &wrong)));
        show(9, number(Excel12(xlUDF, &got, 1, &wrong)));
        got = number(0);
        if (Excel12(xlSheetNm, &got, 1, &wrong) != xlretInvXloper || got.xltype != xltypeErr) show(9, number(-1));
        status = Excel12(xlfEvaluate, &got, 1, &away);
        show(10, status == xlretSuccess ? got : number(-status));
        status = Excel12(xlfGetToolbar, &got, 2, &one, &test);
        show(11, status == xlretSuccess ? got : number(-status));
        show(12, number(Excel12(xlcWorkspace, 0, 4, &skip, &skip, &skip, &off)));
    }
    return 1;
}

__declspec(dllexport) int WINAPI xlAutoOpen(void) {
    XLOPER12 module, name = text(L"\006Idioms"), type = text(L"\001A"), none, two = text(L"\0012"), rows[4], menu, bar = number(10);
    none.xltype = xltypeMissing;
    Excel12(xlGetName, &module, 0);
    Excel12(xlfRegister, 0, 6, &module, &name, &type, &name, &none, &two);
    { XLOPER12 nowhere = text(L"\007Nowhere"), value = text(L"\001Q"); Excel12(xlfRegister, 0, 4, &module, &nowhere, &value, &nowhere); }
    Excel12(xlFree, 0, 1, &module);
    rows[0] = text(L"\006Idioms"); rows[1] = text(L"\000"); rows[2] = text(L"\002Go"); rows[3] = name;
    menu.xltype = xltypeMulti; menu.val.array.lparray = rows; menu.val.array.rows = 2; menu.val.array.columns = 2;
    Excel12(xlfAddMenu, 0, 2, &bar, &menu);
    return 1;
}
