/*
 * An add-in whose functions run its own exports through the host (xlfCall), so that the host is
 * called back while it answers a callback. xlAutoFree12 counts what comes back to it.
 * Linux: cc -shared -fPIC -fshort-wchar -I<abi>/include nested_addin.c <abi>/include/xlcall.c
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

static int freed = 0, commands = 0, ended = 0, cancelled = 0;

static void text(XLOPER12 *oper, const wchar_t *chars) {
    size_t length = xlcall_wcslen(chars);
    XCHAR *buffer = (XCHAR *)malloc((length + 1) * sizeof(XCHAR));
    buffer[0] = (XCHAR)length;
    memcpy(buffer + 1, chars, length * sizeof(XCHAR));
    oper->xltype = xltypeStr;
    oper->val.str = buffer;
}

/* What CALL(this add-in, procedure, types) gives, or minus the C API's return code. */
static double call(const wchar_t *procedure, const wchar_t *types) {
    XLOPER12 dll, parts[2], result;
    double value;
    int status;
    Excel12(xlGetName, &dll, 0);
    text(&parts[0], procedure);
    text(&parts[1], types);
    status = Excel12(xlfCall, &result, 3, &dll, &parts[0], &parts[1]);
    free(parts[0].val.str);
    free(parts[1].val.str);
    Excel12(xlFree, 0, 1, &dll);
    if (status != xlretSuccess) return -status;
    value = (result.xltype & 0x0fff) == xltypeNum ? result.val.num : -1000.0;
    Excel12(xlFree, 0, 1, &result);
    return value;
}

/* Calls the host back from inside the call, and returns memory of its own. */
EXPORT LPXLOPER12 __stdcall NestedInner(void) {
    LPXLOPER12 result = (LPXLOPER12)calloc(1, sizeof(XLOPER12));
    XLOPER12 x, y, sum;
    x.xltype = y.xltype = xltypeNum;
    x.val.num = 20;
    y.val.num = 22;
    result->xltype = xltypeNum | xlbitDLLFree;
    result->val.num = Excel12(xlfSum, &sum, 2, &x, &y) == xlretSuccess ? sum.val.num : -2000.0;
    return result;
}
/* The result has an error number that doesn't exist: the host can't read it. */
EXPORT LPXLOPER12 __stdcall NestedUnreadable(void) {
    LPXLOPER12 result = (LPXLOPER12)calloc(1, sizeof(XLOPER12));
    result->xltype = xltypeErr | xlbitDLLFree;
    result->val.err = 99;
    return result;
}
/* A counted text with a length no text has, and only one character behind it. */
EXPORT XCHAR *__stdcall NestedTooLong(void) {
    static XCHAR counted[2] = {40000, 'x'};
    return counted;
}
EXPORT void __stdcall xlAutoFree12(LPXLOPER12 oper) {
    freed++;
    free(oper);
}

EXPORT double __stdcall NestedOuter(void) {
    double inner = call(L"NestedInner", L"Q");
    XLOPER12 x, sum;
    x.xltype = xltypeNum;
    x.val.num = inner;
    /* This function's own callbacks are answered again after the call. */
    return Excel12(xlfSum, &sum, 1, &x) == xlretSuccess ? sum.val.num : -3000.0;
}
EXPORT double __stdcall NestedCallsUnreadable(void) { return call(L"NestedUnreadable", L"Q"); }
EXPORT double __stdcall NestedCallsTooLong(void) { return call(L"NestedTooLong", L"D%"); }
EXPORT double __stdcall NestedFreed(void) { return freed; }
EXPORT double __stdcall NestedCommands(void) { return commands; }
/* What xlEventRegister calls. An end counts 1, and 100 when a cancellation came just before it. */
EXPORT int __stdcall NestedEnded(void) { return ended += cancelled > ended ? 100 : 1, 1; }
EXPORT int __stdcall NestedCancelled(void) { return cancelled = ended + 1, 1; }
EXPORT double __stdcall NestedEndings(void) { return ended; }
EXPORT double __stdcall NestedSafe(double x) { return x * 2; }
EXPORT int __stdcall NestedCommand(void) { return ++commands, 1; }

static int add(LPXLOPER12 dll, const wchar_t *procedure, const wchar_t *types, double kind) {
    XLOPER12 parts[4], number, id;
    int index, status;
    text(&parts[0], procedure);
    text(&parts[1], types);
    text(&parts[2], procedure);
    text(&parts[3], L"");
    number.xltype = xltypeNum;
    number.val.num = kind;
    status = Excel12(xlfRegister, &id, 6, dll, &parts[0], &parts[1], &parts[2], &parts[3], &number);
    for (index = 0; index < 4; index++) free(parts[index].val.str);
    return status == xlretSuccess && id.xltype == xltypeNum;
}
/* Registers a function of another add-in, as if it were this one's. */
EXPORT int __stdcall NestedRegisterFrom(XCHAR *counted) {
    XLOPER12 dll;
    dll.xltype = xltypeStr;
    dll.val.str = counted;
    return add(&dll, L"DnaPortableAdd", L"BBB", 1);
}
static int listen(const wchar_t *procedure, int event) {
    XLOPER12 name, number;
    int status;
    text(&name, procedure);
    number.xltype = xltypeInt;
    number.val.w = event;
    status = Excel12(xlEventRegister, 0, 2, &name, &number);
    free(name.val.str);
    return status == xlretSuccess;
}
EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 dll;
    int ok;
    if (Excel12(xlGetName, &dll, 0) != xlretSuccess) return 0;
    ok = add(&dll, L"NestedOuter", L"B#", 1) && add(&dll, L"NestedCallsUnreadable", L"B#", 1) &&
         add(&dll, L"NestedCallsTooLong", L"B#", 1) && add(&dll, L"NestedFreed", L"B", 1) &&
         add(&dll, L"NestedCommands", L"B", 1) && add(&dll, L"NestedSafe", L"BB$", 1) &&
         add(&dll, L"NestedCommand", L"J", 2) &&
         add(&dll, L"NestedRegisterFrom", L"JD%", 2) && add(&dll, L"NestedEndings", L"B", 1) &&
         listen(L"NestedEnded", 1) && listen(L"NestedCancelled", 2);
    Excel12(xlFree, 0, 1, &dll);
    return ok;
}
EXPORT int __stdcall xlAutoClose(void) { return 1; }
