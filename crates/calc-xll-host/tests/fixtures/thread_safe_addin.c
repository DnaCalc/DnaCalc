/* An add-in whose function Excel may call from a calculation thread ("$" in its types). */
#include "xlcall.h"

EXPORT double __stdcall ThreadSafeAdd(double a, double b) { return a + b; }

EXPORT int __stdcall xlAutoOpen(void) {
    static XCHAR procedure[] = {13, 'T', 'h', 'r', 'e', 'a', 'd', 'S', 'a', 'f', 'e', 'A', 'd', 'd'};
    static XCHAR types[] = {4, 'B', 'B', 'B', '$'};
    XLOPER12 dll, id, parts[3];
    int status;
    if (Excel12(xlGetName, &dll, 0) != xlretSuccess) return 0;
    parts[0].xltype = parts[1].xltype = parts[2].xltype = xltypeStr;
    parts[0].val.str = parts[2].val.str = procedure;
    parts[1].val.str = types;
    status = Excel12(xlfRegister, &id, 4, &dll, &parts[0], &parts[1], &parts[2]);
    Excel12(xlFree, 0, 1, &dll);
    return status == xlretSuccess;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
