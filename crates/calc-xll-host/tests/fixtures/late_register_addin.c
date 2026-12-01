/*
 * dc-xiqbe.5: an add-in that registers one function when it opens and another later, from a
 * command, the way Excel-DNA's QueueAsMacro(RegisterMethods) does.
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

EXPORT double __stdcall EarlyFromA(double a) { return a; }
EXPORT double __stdcall LateFromA(double a) { return a + 1; }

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

EXPORT int __stdcall RegisterLateInA(void) { return register_one(L"LateFromA", L"BB", L"LATE_FROM_A", 1.0); }

EXPORT int __stdcall xlAutoOpen(void) {
    return register_one(L"EarlyFromA", L"BB", L"EARLY_FROM_A", 1.0) &&
           register_one(L"RegisterLateInA", L"J", L"RegisterLateInA", 2.0);
}
EXPORT int __stdcall xlAutoClose(void) { return 1; }
