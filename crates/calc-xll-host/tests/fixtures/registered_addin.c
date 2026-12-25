/*
 * dc-17spk.17: gives commands to a key, a time and a calculation while it opens, as Excel-DNA does with its shortcuts,
 * and works in the workbook that xlcNew makes.
 */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

static void ascii(LPXLOPER12 o, const char *text) {
    size_t n = strlen(text), i;
    o->xltype = xltypeStr;
    o->val.str = malloc((n + 1) * sizeof(XCHAR));
    o->val.str[0] = (XCHAR)n;
    for (i = 0; i < n; i++) o->val.str[i + 1] = (XCHAR)text[i];
}
static XLOPER12 number(double value) {
    XLOPER12 o;
    o.xltype = xltypeNum;
    o.val.num = value;
    return o;
}
static XLOPER12 flag(int on) {
    XLOPER12 o;
    o.xltype = xltypeBool;
    o.val.xbool = on;
    return o;
}

/* One cell of the active sheet. */
static XLMREF12 area;
static XLOPER12 cell(int row, int column) {
    XLOPER12 o, sheet;
    Excel12(xlSheetId, &sheet, 0);
    area.count = 1;
    area.reftbl[0].rwFirst = area.reftbl[0].rwLast = row - 1;
    area.reftbl[0].colFirst = area.reftbl[0].colLast = column - 1;
    o.xltype = xltypeRef;
    o.val.mref.lpmref = &area;
    o.val.mref.idSheet = sheet.val.mref.idSheet;
    return o;
}
static void put(int row, int column, LPXLOPER12 value) {
    XLOPER12 at = cell(row, column), done;
    Excel12(xlSet, &done, 2, &at, value);
}

/* Row 1: the name of the new workbook's sheet, what a cell of it holds, and the name of the sheet after it closed. */
EXPORT int __stdcall InNewBook(void) {
    XLOPER12 one = number(1), value = number(42), no = flag(0), done, at, name, held, back;
    Excel12(xlcNew, &done, 1, &one);
    put(1, 1, &value);
    at = cell(1, 1);
    Excel12(xlCoerce, &held, 1, &at);
    Excel12(xlSheetNm, &name, 1, &at);
    Excel12(xlcFileClose, &done, 1, &no);
    put(1, 1, &name);
    put(1, 2, &held);
    at = cell(1, 1);
    Excel12(xlSheetNm, &back, 1, &at);
    put(1, 3, &back);
    Excel12(xlFree, 0, 2, &name, &back);
    return 1;
}
/* Counts the calculations in A2. It writes a cell, which must not make it run again. */
EXPORT int __stdcall Calculated(void) {
    XLOPER12 at = cell(2, 1), held, more;
    Excel12(xlCoerce, &held, 1, &at);
    more = number(held.xltype == xltypeNum ? held.val.num + 1 : 1);
    put(2, 1, &more);
    return 1;
}
EXPORT int __stdcall AtTime(void) {
    XLOPER12 yes = flag(1);
    put(3, 1, &yes);
    return 1;
}
/* A4: the status of a command that DNA Calc does not have, called twice. */
EXPORT int __stdcall Missing(void) {
    XLOPER12 one = number(1), done, status;
    Excel12(xlcGoalSeek, &done, 1, &one);
    status = number(Excel12(xlcGoalSeek, &done, 1, &one));
    put(4, 1, &status);
    return 1;
}
/* A5: a number. B5: the sum of A4:A5. C5: whether the clock runs. */
EXPORT int __stdcall Functions(void) {
    XLOPER12 half = number(2.5), at, sum, now, late;
    put(5, 1, &half);
    at = cell(4, 1);
    area.reftbl[0].rwLast = 4;
    Excel12(xlfSum, &sum, 1, &at);
    put(5, 2, &sum);
    late = flag(Excel12(xlfNow, &now, 0) == xlretSuccess && now.val.num > 40000);
    put(5, 3, &late);
    return 1;
}
EXPORT int __stdcall MakeBook(void) {
    XLOPER12 one = number(1), done;
    Excel12(xlcNew, &done, 1, &one);
    return 1;
}
/* Closes the workbook that it begins with. A6: the sheet that is in front then. */
EXPORT int __stdcall CloseBook(void) {
    XLOPER12 no = flag(0), done, at, name;
    Excel12(xlcFileClose, &done, 1, &no);
    at = cell(6, 1);
    Excel12(xlSheetNm, &name, 1, &at);
    put(6, 1, &name);
    Excel12(xlFree, 0, 1, &name);
    return 1;
}

static void enter(LPXLOPER12 dll, const char *procedure) {
    XLOPER12 p[4], kind = number(2), id;
    int i;
    ascii(&p[0], procedure); ascii(&p[1], "J"); ascii(&p[2], procedure); ascii(&p[3], "");
    Excel12(xlfRegister, &id, 6, dll, &p[0], &p[1], &p[2], &p[3], &kind);
    for (i = 0; i < 4; i++) free(p[i].val.str);
}
static void key(const char *which, const char *command) {
    XLOPER12 a, b, done;
    ascii(&a, which); ascii(&b, command);
    Excel12(xlcOnKey, &done, 2, &a, &b);
    free(a.val.str); free(b.val.str);
}
EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 dll, none, name, time = number(40000.5), done;
    Excel12(xlGetName, &dll, 0);
    enter(&dll, "InNewBook"); enter(&dll, "Calculated"); enter(&dll, "AtTime"); enter(&dll, "Missing");
    enter(&dll, "Functions"); enter(&dll, "MakeBook"); enter(&dll, "CloseBook");
    Excel12(xlFree, 0, 1, &dll);
    key("^+n", "InNewBook");
    key("^+m", "Missing");
    key("^+f", "Functions"); key("^+b", "MakeBook"); key("^+q", "CloseBook");
    none.xltype = xltypeMissing;
    ascii(&name, "Calculated");
    Excel12(xlcOnRecalc, &done, 2, &none, &name);
    free(name.val.str);
    ascii(&name, "AtTime");
    Excel12(xlcOnTime, &done, 2, &time, &name);
    free(name.val.str);
    return 1;
}
