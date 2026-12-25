/* Two worksheet functions and a command in C. The same file builds as an .xll for Excel on Windows and for DNA Calc on Linux:
 *
 *   cc -shared -fPIC -fshort-wchar -I<include> -o first.xll first.c <include>/xlcall.c
 *   cl /LD first.c <Excel SDK>\src\xlcall.cpp /Fefirst.xll
 *
 * <include> is crates/calc-xll-abi/include of the DNA Calc repository.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

/* Excel's strings start with their length. MSVC's and this header's wchar_t both have 16 bits. */
static XLOPER12 text(const wchar_t *chars) {
    XLOPER12 value;
    size_t length = 0;
    while (chars[length]) length++;
    value.xltype = xltypeStr;
    value.val.str = malloc((length + 1) * sizeof(XCHAR));
    value.val.str[0] = (XCHAR)length;
    memcpy(value.val.str + 1, chars, length * sizeof(XCHAR));
    return value;
}

EXPORT double __stdcall HYPOTENUSE_SQUARED(double a, double b) { return a * a + b * b; }

/* Q: any value or range comes in as an XLOPER12. K%: an array of numbers. */
EXPORT LPXLOPER12 __stdcall COUNT_TEXT(LPXLOPER12 cells) {
    LPXLOPER12 answer = calloc(1, sizeof(XLOPER12));
    answer->xltype = xltypeNum | xlbitDLLFree; /* xlAutoFree12 is called for it */
    if (cells->xltype == xltypeStr) answer->val.num = 1;
    if (cells->xltype == xltypeMulti)
        for (int i = 0; i < cells->val.array.rows * cells->val.array.columns; i++)
            if (cells->val.array.lparray[i].xltype == xltypeStr) answer->val.num += 1;
    return answer;
}

EXPORT void __stdcall xlAutoFree12(LPXLOPER12 value) { free(value); }

/* A command may write cells: it puts a greeting into the active cell. */
EXPORT int __stdcall GREET_HERE(void) {
    XLOPER12 cell, greeting = text(L"Hello from C");
    if (Excel12(xlfActiveCell, &cell, 0) == xlretSuccess) {
        Excel12(xlSet, 0, 2, &cell, &greeting);
        Excel12(xlFree, 0, 1, &cell);
    }
    free(greeting.val.str);
    return 1;
}

/* name in the library, types, name on the sheet, argument names, 1 for a function or 2 for a command */
static void add(LPXLOPER12 xll, const wchar_t *procedure, const wchar_t *types, const wchar_t *arguments, double kind) {
    XLOPER12 name = text(procedure), type = text(types), list = text(arguments), macro;
    macro.xltype = xltypeNum;
    macro.val.num = kind;
    Excel12(xlfRegister, 0, 6, xll, &name, &type, &name, &list, &macro);
    free(name.val.str);
    free(type.val.str);
    free(list.val.str);
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 xll;
    if (Excel12(xlGetName, &xll, 0) != xlretSuccess) return 0;
    add(&xll, L"HYPOTENUSE_SQUARED", L"BBB$", L"a,b", 1);
    add(&xll, L"COUNT_TEXT", L"QQ$", L"cells", 1);
    add(&xll, L"GREET_HERE", L"J", L"", 2);
    Excel12(xlFree, 0, 1, &xll);
    return 1;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
