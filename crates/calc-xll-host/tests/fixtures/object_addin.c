/* Excel's objects (xlDnaObject) in worksheet functions, and Application.Run between an add-in's own functions. */
#include <stdlib.h>
#include "xlcall.h"


static void text(LPXLOPER12 value, const wchar_t *source) {
    int length = 0, index;
    XCHAR *copy;
    while (source[length]) length++;
    copy = malloc((length + 1) * sizeof *copy);
    copy[0] = (XCHAR)length;
    for (index = 0; index < length; index++) copy[index + 1] = source[index];
    value->xltype = xltypeStr;
    value->val.str = copy;
}

static void number(LPXLOPER12 value, double from) {
    value->xltype = xltypeNum;
    value->val.num = from;
}

/* One call of `member` of `target`, with up to two arguments. The answer's text or number, or the text of its error. */
static void ask(LPXLOPER12 result, double target, const wchar_t *member, const wchar_t *how, int count, LPXLOPER12 one, LPXLOPER12 two) {
    XLOPER12 head[4], answer;
    LPXLOPER12 all[6];
    int index, status;
    number(&head[0], target);
    text(&head[1], member);
    text(&head[2], how);
    text(&head[3], L"");
    for (index = 0; index < 4; index++) all[index] = &head[index];
    all[4] = one;
    all[5] = two;
    status = Excel12v(xlDnaObject, &answer, 4 + count, all);
    for (index = 1; index < 4; index++) free(head[index].val.str);
    if (status != xlretSuccess || (answer.xltype & 0x0fff) != xltypeMulti) {
        number(result, -status);
        return;
    }
    LPXLOPER12 cells = answer.val.array.lparray;
    /* An error is `x` and its number, and below it its words. */
    LPXLOPER12 told = cells[0].val.str[1] == 'x' ? &cells[3] : &cells[1];
    if ((told->xltype & 0x0fff) == xltypeStr) {
        wchar_t copy[256];
        int length = told->val.str[0] < 255 ? told->val.str[0] : 255;
        for (index = 0; index < length; index++) copy[index] = told->val.str[index + 1];
        copy[length] = 0;
        text(result, copy);
    } else number(result, told->val.num);
    Excel12(xlFree, 0, 1, &answer);
}

static LPXLOPER12 given_back(XLOPER12 value) {
    LPXLOPER12 own = malloc(sizeof *own);
    *own = value;
    own->xltype |= xlbitDLLFree;
    return own;
}

EXPORT void __stdcall xlAutoFree12(LPXLOPER12 value) {
    if ((value->xltype & 0x0fff) == xltypeStr) free(value->val.str);
    free(value);
}

EXPORT LPXLOPER12 __stdcall ObjSheet(void) {
    XLOPER12 sheet, name;
    ask(&sheet, 0, L"ActiveSheet", L"get", 0, 0, 0);
    ask(&name, sheet.val.num, L"Name", L"get", 0, 0, 0);
    return given_back(name);
}

EXPORT LPXLOPER12 __stdcall ObjRead(LPXLOPER12 address, LPXLOPER12 member) {
    XLOPER12 range, value;
    wchar_t name[64];
    int index;
    for (index = 0; index < member->val.str[0] && index < 63; index++) name[index] = member->val.str[index + 1];
    name[index] = 0;
    ask(&range, 0, L"Range", L"get", 1, address, 0);
    ask(&value, range.val.num, name, L"get", 0, 0, 0);
    return given_back(value);
}

EXPORT LPXLOPER12 __stdcall ObjWrite(LPXLOPER12 address) {
    XLOPER12 range, five, value;
    ask(&range, 0, L"Range", L"get", 1, address, 0);
    number(&five, 5);
    ask(&value, range.val.num, L"Value", L"put", 1, &five, 0);
    return given_back(value);
}

EXPORT double __stdcall ObjTwice(double x) { return 2 * x; }

/* The argument is a reference, and goes on as one. */
EXPORT LPXLOPER12 __stdcall ObjRun(LPXLOPER12 cell) {
    XLOPER12 name, value;
    text(&name, L"ObjTwice");
    ask(&value, 0, L"Run", L"call", 2, &name, cell);
    free(name.val.str);
    return given_back(value);
}

EXPORT int __stdcall ObjCommand(void) {
    XLOPER12 name, given, value, address, range;
    text(&name, L"ObjTwice");
    number(&given, 21);
    ask(&value, 0, L"Run", L"call", 2, &name, &given);
    text(&address, L"B9");
    ask(&range, 0, L"Range", L"get", 1, &address, 0);
    ask(&given, range.val.num, L"Value", L"put", 1, &value, 0);
    free(name.val.str);
    free(address.val.str);
    return 1;
}

static int add(LPXLOPER12 dll, const wchar_t *procedure, const wchar_t *types, double kind) {
    XLOPER12 parts[5], id;
    LPXLOPER12 arguments[6];
    int index, status;
    text(&parts[0], procedure);
    text(&parts[1], types);
    text(&parts[2], procedure);
    text(&parts[3], L"");
    number(&parts[4], kind);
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
    ok = add(&dll, L"ObjSheet", L"Q#", 1) && add(&dll, L"ObjRead", L"QQQ#", 1) && add(&dll, L"ObjWrite", L"QQ#", 1) &&
         add(&dll, L"ObjTwice", L"BB", 1) && add(&dll, L"ObjRun", L"QU#", 1) && add(&dll, L"ObjCommand", L"J", 2);
    Excel12(xlFree, 0, 1, &dll);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
