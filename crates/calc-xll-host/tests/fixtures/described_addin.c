/*
 * An add-in that registers its functions without any text and describes them only when it is asked, through the
 * hidden function RegistrationInfo_<guid> that ExcelDna.IntelliSense calls. Like xlOil it tells of each function once.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

enum { COLUMNS = 12, ROWS = 3 };

static void text(XLOPER12 *oper, const wchar_t *chars) {
    size_t length = xlcall_wcslen(chars);
    XCHAR *buffer = (XCHAR *)malloc((length + 1) * sizeof(XCHAR));
    buffer[0] = (XCHAR)length;
    memcpy(buffer + 1, chars, length * sizeof(XCHAR));
    oper->xltype = xltypeStr;
    oper->val.str = buffer;
}

static int register_one(const wchar_t *procedure, const wchar_t *types, const wchar_t *name, double macro_type) {
    XLOPER12 dll, parts[4], kind, id;
    LPXLOPER12 arguments[6];
    int index, status;
    if (Excel12(xlGetName, &dll, 0) != xlretSuccess) return 0;
    text(&parts[0], procedure);
    text(&parts[1], types);
    text(&parts[2], name);
    text(&parts[3], L"");
    kind.xltype = xltypeNum;
    kind.val.num = macro_type;
    arguments[0] = &dll;
    for (index = 0; index < 4; index++) arguments[index + 1] = &parts[index];
    arguments[5] = &kind;
    status = Excel12v(xlfRegister, &id, 6, arguments);
    for (index = 0; index < 4; index++) free(parts[index].val.str);
    Excel12(xlFree, 0, 1, &dll);
    return status == xlretSuccess;
}

static const wchar_t *pending[ROWS - 1];
static double version = 0;

EXPORT double __stdcall Described(double a, double b) { return a + b; }

EXPORT LPXLOPER12 __stdcall RegistrationInfo(LPXLOPER12 asked) {
    static XLOPER12 cells[ROWS * COLUMNS], answer;
    int row, column;
    /* Asked with anything but the version of its last answer, it says so. */
    if ((asked->xltype & 0x0fff) != xltypeNum || asked->val.num != version - 1) {
        answer.xltype = xltypeErr;
        answer.val.err = xlerrValue;
        return &answer;
    }
    if (!pending[0]) {
        answer.xltype = xltypeErr;
        answer.val.err = xlerrNum;
        return &answer;
    }
    for (column = 0; column < ROWS * COLUMNS; column++) {
        cells[column].xltype = xltypeErr;
        cells[column].val.err = xlerrNA;
    }
    text(&cells[0], L"described_addin.xll");
    cells[1].xltype = xltypeNum;
    cells[1].val.num = version++;
    for (row = 1; row < ROWS && pending[row - 1]; row++) {
        XLOPER12 *own = cells + row * COLUMNS;
        own[0].xltype = xltypeNil;
        text(&own[3], pending[row - 1]);
        text(&own[4], L"first,[second]");
        text(&own[8], L"My category");
        text(&own[9], L"Told when asked");
        text(&own[10], L"The one");
        text(&own[11], L"The other");
        pending[row - 1] = 0;
    }
    answer.xltype = xltypeMulti;
    answer.val.array.lparray = cells;
    answer.val.array.rows = ROWS;
    answer.val.array.columns = COLUMNS;
    return &answer;
}

EXPORT int __stdcall DescribeMore(void) {
    pending[0] = L"DESCRIBED.LATE";
    return register_one(L"Described", L"BBB", L"DESCRIBED.LATE", 1.0);
}

EXPORT int __stdcall xlAutoOpen(void) {
    version = 0;
    pending[0] = L"DESCRIBED";
    /* Another add-in's function. */
    pending[1] = L"DnaPortableAdd";
    return register_one(L"Described", L"BBB", L"DESCRIBED", 1.0) &&
           register_one(L"RegistrationInfo", L"QQ", L"RegistrationInfo_0123456789abcdef0123456789abcdef", 0.0) &&
           register_one(L"DescribeMore", L"J", L"DescribeMore", 2.0);
}
EXPORT int __stdcall xlAutoClose(void) { return 1; }
