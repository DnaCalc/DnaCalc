/*
 * A C add-in whose functions keep to their arguments, or do more: what fast-calc watches for
 * (docs/design/fast-calc/SPEC.md 5.3). Written against calc-xll-abi/include/xlcall.h.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

static void text(XLOPER12 *oper, const wchar_t *chars) {
    size_t length = xlcall_wcslen(chars);
    XCHAR *buffer = (XCHAR *)malloc((length + 1) * sizeof(XCHAR));
    buffer[0] = (XCHAR)length;
    memcpy(buffer + 1, chars, length * sizeof(XCHAR));
    oper->xltype = xltypeStr;
    oper->val.str = buffer;
}
static void number(XLOPER12 *oper, double value) {
    oper->xltype = xltypeNum;
    oper->val.num = value;
}
/* The number that a reference shows, or -1. */
static double shown(LPXLOPER12 reference) {
    XLOPER12 value, type;
    type.xltype = xltypeInt;
    type.val.w = xltypeNum;
    if (Excel12(xlCoerce, &value, 2, reference, &type) != xlretSuccess || value.xltype != xltypeNum) return -1.0;
    return value.val.num;
}

EXPORT double __stdcall DnaTrialTwice(double x) { return 2.0 * x; }

/* Gets a reference and reads it. */
EXPORT double __stdcall DnaTrialReads(LPXLOPER12 cell) { return shown(cell) + 1.0; }

/* The same, registered with #. */
EXPORT double __stdcall DnaTrialMacro(LPXLOPER12 cell) { return shown(cell) + 1.0; }

/* Its own row, and a worksheet function. */
EXPORT double __stdcall DnaTrialRow(double x) {
    XLOPER12 caller, given, sum;
    double row;
    if (Excel12(xlfCaller, &caller, 0) != xlretSuccess || caller.xltype != xltypeSRef) return -1.0;
    row = caller.val.sref.ref.rwFirst + 1.0;
    number(&given, x);
    number(&caller, row);
    if (Excel12(xlfSum, &sum, 2, &given, &caller) != xlretSuccess) return -2.0;
    return sum.val.num;
}

/* Volatile for large numbers only. */
EXPORT double __stdcall DnaTrialRestless(double x) {
    XLOPER12 yes;
    yes.xltype = xltypeBool;
    yes.val.xbool = 1;
    if (x > 100.0) Excel12(xlfVolatile, 0, 1, &yes);
    return x;
}

/* Reads J1 of its sheet, which is not among its arguments. */
EXPORT double __stdcall DnaTrialElsewhere(double x) {
    XLOPER12 cell;
    memset(&cell, 0, sizeof cell);
    cell.xltype = xltypeSRef;
    cell.val.sref.count = 1;
    cell.val.sref.ref.colFirst = cell.val.sref.ref.colLast = 9;
    return x + shown(&cell);
}

/* Asks for the name of the document. */
EXPORT double __stdcall DnaTrialLooks(double x) {
    XLOPER12 which, name;
    number(&which, 76.0);
    if (Excel12(xlfGetDocument, &name, 1, &which) == xlretSuccess) Excel12(xlFree, 0, 1, &name);
    return x;
}

/* One of DNA Calc's own functions through xlUDF: what the call is for, or 0 where the name isn't known. */
static int ask(LPXLOPER12 result, const wchar_t *name, const wchar_t *reason) {
    XLOPER12 function, because;
    int status;
    text(&function, name);
    text(&because, reason);
    status = Excel12(xlUDF, result, reason[0] ? 2 : 1, &function, &because);
    free(function.val.str);
    free(because.val.str);
    return status == xlretSuccess && result->xltype != xltypeErr;
}

/* 1 calculation, 2 search, 3 exploring, 4 entry, by the second letter of the word. */
EXPORT double __stdcall DnaTrialPurpose(double x) {
    XLOPER12 word;
    double which = -1.0;
    if (!ask(&word, L"DNACALC.PURPOSE", L"")) return 0.0;
    if (word.xltype & xltypeStr) {
        switch (word.val.str[2]) {
        case 'a': which = 1.0; break;
        case 'e': which = 2.0; break;
        case 'x': which = 3.0; break;
        case 'n': which = 4.0; break;
        }
    }
    Excel12(xlFree, 0, 1, &word);
    return x + which / 10.0;
}

EXPORT double __stdcall DnaTrialHolds(double x) {
    XLOPER12 held;
    ask(&held, L"DNACALC.HOLDBACK", L"it asks the bank");
    return x;
}

EXPORT void __stdcall DnaTrialLater(double x, LPXLOPER12 handle) {
    XLOPER12 value, done;
    number(&value, x);
    Excel12(xlAsyncReturn, &done, 2, handle, &value);
}

static int register_function(LPXLOPER12 dll, const wchar_t *procedure, const wchar_t *types) {
    XLOPER12 parts[5], id;
    LPXLOPER12 arguments[6];
    int index, status;
    text(&parts[0], procedure);
    text(&parts[1], types);
    text(&parts[2], procedure);
    text(&parts[3], L"");
    number(&parts[4], 1.0);
    arguments[0] = dll;
    for (index = 0; index < 5; index++) arguments[index + 1] = &parts[index];
    status = Excel12v(xlfRegister, &id, 6, arguments);
    for (index = 0; index < 4; index++) free(parts[index].val.str);
    return status == xlretSuccess;
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 dll;
    int ok;
    if (Excel12(xlGetName, &dll, 0) != xlretSuccess) return 0;
    ok = register_function(&dll, L"DnaTrialTwice", L"BB") && register_function(&dll, L"DnaTrialReads", L"BU") &&
         register_function(&dll, L"DnaTrialRow", L"BB") && register_function(&dll, L"DnaTrialRestless", L"BB#") &&
         register_function(&dll, L"DnaTrialElsewhere", L"BB#") && register_function(&dll, L"DnaTrialLooks", L"BB#") &&
         register_function(&dll, L"DnaTrialLater", L">BX");
    ok = ok && register_function(&dll, L"DnaTrialMacro", L"BU#");
    ok = ok && register_function(&dll, L"DnaTrialPurpose", L"BB$") && register_function(&dll, L"DnaTrialHolds", L"BB");
    Excel12(xlFree, 0, 1, &dll);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
