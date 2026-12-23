/*
 * An add-in for the page's own tests. page_xll.wasm is this file, built with Emscripten (LLVM 23):
 *   emcc -O2 -fshort-wchar --no-entry -sSTANDALONE_WASM -sALLOW_MEMORY_GROWTH -I<abi>/include
 *        page_xll.c <abi>/include/xlcall.c -o page_xll.wasm
 * Nothing in it is particular to a page: the same source builds as an .xll and as a Linux library.
 */
#include "xlcall.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

static XLOPER12 number(double value) {
    XLOPER12 oper;
    oper.xltype = xltypeNum;
    oper.val.num = value;
    return oper;
}

/* A counted string in static storage: xlfRegister copies it. */
static XLOPER12 text(const wchar_t *chars, XCHAR *buffer) {
    XLOPER12 oper;
    size_t length = xlcall_wcslen(chars);
    buffer[0] = (XCHAR)length;
    memcpy(buffer + 1, chars, length * sizeof(XCHAR));
    oper.xltype = xltypeStr;
    oper.val.str = buffer;
    return oper;
}

EXPORT double __stdcall Hypotenuse(double a, double b) { return sqrt(a * a + b * b); }

/* Its argument is the reference: the cells are read here, through the host. */
EXPORT LPXLOPER12 __stdcall SumOfSquares(LPXLOPER12 where) {
    static XLOPER12 result;
    XLOPER12 cells, type = number(xltypeMulti);
    double sum = 0;
    int index, status = Excel12(xlCoerce, &cells, 2, where, &type);
    if (status != xlretSuccess) return 0;
    for (index = 0; index < cells.val.array.rows * cells.val.array.columns; index++) {
        LPXLOPER12 cell = &cells.val.array.lparray[index];
        if ((cell->xltype & 0x0fff) == xltypeNum) sum += cell->val.num * cell->val.num;
    }
    Excel12(xlFree, 0, 1, &cells);
    result = number(sum);
    return &result;
}

/* The caller's sheet, as xlSheetNm names it, in memory that xlAutoFree12 releases. */
EXPORT LPXLOPER12 __stdcall CallerSheet(void) {
    XLOPER12 caller, name;
    LPXLOPER12 result = (LPXLOPER12)calloc(1, sizeof(XLOPER12));
    result->xltype = xltypeErr | xlbitDLLFree;
    result->val.err = xlerrValue;
    if (Excel12(xlfCaller, &caller, 0) != xlretSuccess) return result;
    if (Excel12(xlSheetNm, &name, 1, &caller) == xlretSuccess) {
        size_t bytes = ((size_t)name.val.str[0] + 1) * sizeof(XCHAR);
        result->val.str = (XCHAR *)malloc(bytes);
        memcpy(result->val.str, name.val.str, bytes);
        result->xltype = xltypeStr | xlbitDLLFree;
        Excel12(xlFree, 0, 1, &name);
    }
    Excel12(xlFree, 0, 1, &caller);
    return result;
}

/* Calls Hypotenuse of this add-in through the host, by name. */
EXPORT double __stdcall Diagonal(double side) {
    XCHAR buffer[32];
    XLOPER12 name = text(L"PAGE.HYPOTENUSE", buffer), length = number(side), result;
    if (Excel12(xlUDF, &result, 3, &name, &length, &length) != xlretSuccess) return -1;
    return result.val.num;
}

/* Asynchronous: its value goes to the handle, in memory that xlAutoFree12 releases, before it returns. */
EXPORT void __stdcall Twice(double value, LPXLOPER12 handle) {
    LPXLOPER12 result = (LPXLOPER12)malloc(sizeof(XLOPER12));
    *result = number(2 * value);
    result->xltype |= xlbitDLLFree;
    Excel12(xlAsyncReturn, 0, 2, handle, result);
}

EXPORT void __stdcall xlAutoFree12(LPXLOPER12 oper) {
    if ((oper->xltype & 0x0fff) == xltypeStr) free(oper->val.str);
    free(oper);
}

static int register_function(LPXLOPER12 file, const wchar_t *procedure, const wchar_t *types, const wchar_t *name,
                             const wchar_t *arguments) {
    XCHAR buffers[4][64];
    XLOPER12 parts[4], id;
    LPXLOPER12 all[5] = {file, &parts[0], &parts[1], &parts[2], &parts[3]};
    parts[0] = text(procedure, buffers[0]);
    parts[1] = text(types, buffers[1]);
    parts[2] = text(name, buffers[2]);
    parts[3] = text(arguments, buffers[3]);
    return Excel12v(xlfRegister, &id, 5, all) == xlretSuccess && id.xltype == xltypeNum;
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 file;
    int ok;
    if (Excel12(xlGetName, &file, 0) != xlretSuccess) return 0;
    ok = register_function(&file, L"Hypotenuse", L"BBB", L"PAGE.HYPOTENUSE", L"a,b") &&
         register_function(&file, L"SumOfSquares", L"QU", L"PAGE.SUMOFSQUARES", L"cells") &&
         register_function(&file, L"CallerSheet", L"Q", L"PAGE.CALLERSHEET", L"") &&
         register_function(&file, L"Diagonal", L"BB", L"PAGE.DIAGONAL", L"side") &&
         register_function(&file, L"Twice", L">BX", L"PAGE.TWICE", L"value");
    Excel12(xlFree, 0, 1, &file);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
