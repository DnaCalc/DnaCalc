/*
 * The portable Excel12/Excel12v for an add-in recompiled off Windows (dc-ljnou). Compile it into
 * the add-in with the add-in's own source; it holds the host callback the loader binds before
 * xlAutoOpen. Windows builds do not compile this file: Excel12v comes from the host there.
 */
#ifndef _WIN32
#include "xlcall.h"
#include <stdarg.h>

static DnaCalcMdCallBack12 host_callback;

EXPORT void DnaCalcBindMdCallBack12(DnaCalcMdCallBack12 callback) { host_callback = callback; }

int Excel12v(int xlfn, LPXLOPER12 operRes, int count, LPXLOPER12 opers[]) {
    if (!host_callback) return xlretFailed;
    return host_callback(xlfn, count, opers, operRes);
}

int Excel12(int xlfn, LPXLOPER12 operRes, int count, ...) {
    LPXLOPER12 opers[255];
    va_list args;
    int index;
    if (count < 0 || count > 255) return xlretInvCount;
    va_start(args, count);
    for (index = 0; index < count; index++) opers[index] = va_arg(args, LPXLOPER12);
    va_end(args);
    return Excel12v(xlfn, operRes, count, opers);
}
#endif
