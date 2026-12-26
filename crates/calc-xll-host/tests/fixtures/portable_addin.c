/*
 * A plain C add-in written against calc-xll-abi/include/xlcall.h. The same source builds as a
 * Windows .xll (cl /LD portable_addin.c) and as a Linux .so
 * (cc -shared -fPIC -fshort-wchar -I<abi>/include portable_addin.c <abi>/include/xlcall.c).
 * dc-ljnou / dc-i85oz: the loader test registers it, calls it from formulas and unloads it.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

typedef char xloper12_is_32_bytes[sizeof(XLOPER12) == 32 ? 1 : -1];
typedef char xloper12_type_at_24[offsetof(XLOPER12, xltype) == 24 ? 1 : -1];
typedef char xlref12_is_16_bytes[sizeof(XLREF12) == 16 ? 1 : -1];
typedef char xchar_is_16_bits[sizeof(XCHAR) == 2 ? 1 : -1];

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

EXPORT double __stdcall DnaPortableAdd(double a, double b) { return a + b; }

/* Adds through the host: Excel12 -> the host's worksheet function SUM. */
EXPORT double __stdcall DnaPortableHostSum(double a, double b) {
    XLOPER12 x, y, result;
    int status;
    number(&x, a);
    number(&y, b);
    status = Excel12(xlfSum, &result, 2, &x, &y);
    if (status != xlretSuccess || result.xltype != xltypeNum) return -1.0;
    return result.val.num;
}

EXPORT LPXLOPER12 __stdcall DnaPortableGreet(LPXLOPER12 name) {
    LPXLOPER12 result = (LPXLOPER12)calloc(1, sizeof(XLOPER12));
    if ((name->xltype & 0x0fff) != xltypeStr) {
        result->xltype = xltypeErr | xlbitDLLFree;
        result->val.err = xlerrValue;
        return result;
    }
    {
        static const wchar_t hello[] = L"Hello, ";
        size_t given = (size_t)name->val.str[0], prefix = xlcall_wcslen(hello);
        XCHAR *buffer = (XCHAR *)malloc((prefix + given + 1) * sizeof(XCHAR));
        buffer[0] = (XCHAR)(prefix + given);
        memcpy(buffer + 1, hello, prefix * sizeof(XCHAR));
        memcpy(buffer + 1 + prefix, name->val.str + 1, given * sizeof(XCHAR));
        result->xltype = xltypeStr | xlbitDLLFree;
        result->val.str = buffer;
    }
    return result;
}

EXPORT void __stdcall xlAutoFree12(LPXLOPER12 oper) {
    if ((oper->xltype & 0x0fff) == xltypeStr) free(oper->val.str);
    free(oper);
}

/* Their types begin with the number of the argument that the answer is in, which they change. */
EXPORT void __stdcall DnaPortableTranspose(FP12 *square) {
    int row, column;
    for (row = 0; row < square->rows; row++)
        for (column = row + 1; column < square->columns; column++) {
            double *one = &square->array[row * square->columns + column], *other = &square->array[column * square->columns + row];
            double kept = *one;
            *one = *other;
            *other = kept;
        }
}

EXPORT void __stdcall DnaPortableFirstRows(double *rows, LPXLOPER12 cells) {
    if ((cells->xltype & 0x0fff) == xltypeMulti && *rows < cells->val.array.rows) cells->val.array.rows = (int)*rows;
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
    ok = register_function(&dll, L"DnaPortableAdd", L"BBB", L"DnaPortableAdd") &&
         register_function(&dll, L"DnaPortableHostSum", L"BBB", L"DnaPortableHostSum") &&
         register_function(&dll, L"DnaPortableGreet", L"QQ", L"DnaPortableGreet") &&
         register_function(&dll, L"DnaPortableTranspose", L"1K%", L"DnaPortableTranspose") &&
         register_function(&dll, L"DnaPortableFirstRows", L"2EQ", L"DnaPortableFirstRows");
    Excel12(xlFree, 0, 1, &dll);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }

EXPORT LPXLOPER12 __stdcall xlAddInManagerInfo12(LPXLOPER12 action) {
    static XLOPER12 info;
    static XLOPER12 error;
    int wanted = (action->xltype & 0x0fff) == xltypeNum ? (int)action->val.num
                 : (action->xltype & 0x0fff) == xltypeInt ? action->val.w : 0;
    if (wanted == 1) {
        static XCHAR name[] = {16, 'P', 'o', 'r', 't', 'a', 'b', 'l', 'e', ' ', 'f', 'i', 'x', 't', 'u', 'r', 'e'};
        info.xltype = xltypeStr;
        info.val.str = name;
        return &info;
    }
    error.xltype = xltypeErr;
    error.val.err = xlerrValue;
    return &error;
}
