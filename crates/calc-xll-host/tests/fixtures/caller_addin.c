/*
 * A C add-in whose one function asks the host for its caller (xlfCaller) and names what it got.
 * Written against calc-xll-abi/include/xlcall.h; the same source builds as a Windows .xll
 * (cl /LD caller_addin.c) and as a Linux .so
 * (cc -shared -fPIC -fshort-wchar -I<abi>/include caller_addin.c <abi>/include/xlcall.c).
 * dc-snz.2: DNA Calc gives the calling cell; the values-only Formula Explorer has no cell to give.
 *
 * DnaCallerKind() returns:
 *   "R<row>C<column>" for a single-cell xltypeSRef (1-based, as R1C1 text),
 *   "error <code>"    for an xltypeErr answer,
 *   "type <xltype>"   for any other operand,
 *   "status <code>"   when the callback itself fails.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

/* A counted string operand: element 0 is the length. Freed by the caller of text(). */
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

/* Appends the decimal digits of a non-negative value; swprintf is not usable with -fshort-wchar. */
static size_t digits(XCHAR *out, size_t at, long value) {
    XCHAR reversed[24];
    size_t count = 0;
    if (value < 0) {
        out[at++] = '-';
        value = -value;
    }
    do {
        reversed[count++] = (XCHAR)('0' + value % 10);
        value /= 10;
    } while (value > 0);
    while (count > 0) out[at++] = reversed[--count];
    return at;
}
static size_t word(XCHAR *out, size_t at, const char *ascii) {
    while (*ascii) out[at++] = (XCHAR)*ascii++;
    return at;
}

EXPORT LPXLOPER12 __stdcall DnaCallerKind(void) {
    static XCHAR answer[64];
    static XLOPER12 result;
    XLOPER12 caller;
    size_t at = 1;
    int status = Excel12(xlfCaller, &caller, 0);
    if (status != xlretSuccess) {
        at = digits(answer, word(answer, at, "status "), status);
    } else {
        switch (caller.xltype & 0x0fff) {
        case xltypeSRef:
            at = word(answer, at, "R");
            at = digits(answer, at, (long)caller.val.sref.ref.rwFirst + 1);
            at = word(answer, at, "C");
            at = digits(answer, at, (long)caller.val.sref.ref.colFirst + 1);
            break;
        case xltypeErr:
            at = digits(answer, word(answer, at, "error "), caller.val.err);
            break;
        default:
            at = digits(answer, word(answer, at, "type "), (long)(caller.xltype & 0x0fff));
            break;
        }
        Excel12(xlFree, 0, 1, &caller);
    }
    answer[0] = (XCHAR)(at - 1);
    result.xltype = xltypeStr;
    result.val.str = answer;
    return &result;
}

static int register_function(LPXLOPER12 dll, const wchar_t *procedure, const wchar_t *types, const wchar_t *name) {
    XLOPER12 parts[5], id;
    LPXLOPER12 arguments[6];
    int index, status;
    text(&parts[0], procedure);
    text(&parts[1], types);
    text(&parts[2], name);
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
    ok = register_function(&dll, L"DnaCallerKind", L"Q", L"DnaCallerKind");
    Excel12(xlFree, 0, 1, &dll);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
