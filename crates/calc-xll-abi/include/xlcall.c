/*
 * The portable Excel12/Excel12v for an add-in recompiled off Windows (dc-ljnou). Compile it into
 * the add-in with the add-in's own source; it holds the host callback the loader binds before
 * xlAutoOpen, and in WebAssembly the callback is an import the host supplies. Windows builds do not
 * compile this file: Excel12v comes from the host there.
 */
#ifndef _WIN32
#include "xlcall.h"
#include <stdarg.h>

#ifdef __wasm__
#include <stdlib.h>

__attribute__((import_module("dnacalc"), import_name("MdCallBack12")))
int DnaCalcHostCallBack12(int xlfn, int count, LPXLOPER12 *opers, LPXLOPER12 result);

/* The host puts arguments and callback results in the add-in's own memory. */
EXPORT void *DnaCalcAlloc(size_t size) { return malloc(size); }
EXPORT void DnaCalcFree(void *block) { free(block); }

int Excel12v(int xlfn, LPXLOPER12 operRes, int count, LPXLOPER12 opers[]) {
    return DnaCalcHostCallBack12(xlfn, count, opers, operRes);
}
#else
static DnaCalcMdCallBack12 host_callback;

EXPORT void DnaCalcBindMdCallBack12(DnaCalcMdCallBack12 callback) { host_callback = callback; }

int Excel12v(int xlfn, LPXLOPER12 operRes, int count, LPXLOPER12 opers[]) {
    if (!host_callback) return xlretFailed;
    return host_callback(xlfn, count, opers, operRes);
}
#endif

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

/* Excel 2003's entries. They reach the host through the same callback, with a number that says the operands are XLOPERs.
 * The page's host has none, and says so as Excel does of a call that failed. */
int Excel4v(int xlfn, LPXLOPER operRes, int count, LPXLOPER opers[]) {
#ifdef __wasm__
    (void)xlfn; (void)operRes; (void)count; (void)opers;
    return xlretFailed;
#else
    return Excel12v(xlfn | 0x40000000, (LPXLOPER12)operRes, count, (LPXLOPER12 *)opers);
#endif
}
int Excel4(int xlfn, LPXLOPER operRes, int count, ...) {
    LPXLOPER opers[255];
    va_list args;
    int index;
    if (count < 0 || count > 255) return xlretInvCount;
    va_start(args, count);
    for (index = 0; index < count; index++) opers[index] = va_arg(args, LPXLOPER);
    va_end(args);
    return Excel4v(xlfn, operRes, count, opers);
}
int XLCallVer(void) { return 12 * 256; }
#endif
