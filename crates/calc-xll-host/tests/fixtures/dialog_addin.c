/* A toolbar of an add-in in C (xlfAddToolbar). One button asks with a dialog box (xlfDialogBox) and writes the last column of
   its answer from A1 down, one waits until the person presses Escape (xlAbort) and one asks with xlcAlert.
   For the page's test it is apps/dna-calc-preview/tests/fixtures/dialog_addin.wasm, built from the repository's root with
   emcc -O2 -fshort-wchar --no-entry -sSTANDALONE_WASM -sALLOW_MEMORY_GROWTH -sERROR_ON_UNDEFINED_SYMBOLS=0 \
     -I crates/calc-xll-abi/include crates/calc-xll-host/tests/fixtures/dialog_addin.c crates/calc-xll-abi/include/xlcall.c \
     -o apps/dna-calc-preview/tests/fixtures/dialog_addin.wasm */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#define pause_a_while() Sleep(10)
#else
#include <time.h>
static void pause_a_while(void) {
    struct timespec rest = {0, 10000000};
    nanosleep(&rest, 0);
}
#endif

static XLOPER12 text(const wchar_t *chars) {
    XLOPER12 value;
    size_t length = 0;
    if (!chars) {
        value.xltype = xltypeNil;
        return value;
    }
    while (chars[length]) length++;
    value.xltype = xltypeStr;
    value.val.str = malloc((length + 1) * sizeof(XCHAR));
    value.val.str[0] = (XCHAR)length;
    memcpy(value.val.str + 1, chars, length * sizeof(XCHAR));
    return value;
}

static XLOPER12 table(int rows, int columns, const wchar_t *const *cells) {
    XLOPER12 value;
    int at;
    value.xltype = xltypeMulti;
    value.val.array.rows = rows;
    value.val.array.columns = columns;
    value.val.array.lparray = malloc(sizeof(XLOPER12) * rows * columns);
    for (at = 0; at < rows * columns; at++) value.val.array.lparray[at] = text(cells[at]);
    return value;
}

static void release(LPXLOPER12 value) {
    int at;
    if (value->xltype == xltypeStr) free(value->val.str);
    if (value->xltype != xltypeMulti) return;
    for (at = 0; at < value->val.array.rows * value->val.array.columns; at++) release(value->val.array.lparray + at);
    free(value->val.array.lparray);
}

static void write_cell(int row, LPXLOPER12 value) {
    XLOPER12 cell;
    cell.xltype = xltypeSRef;
    cell.val.sref.count = 1;
    cell.val.sref.ref.rwFirst = cell.val.sref.ref.rwLast = row;
    cell.val.sref.ref.colFirst = cell.val.sref.ref.colLast = 0;
    Excel12(xlSet, 0, 2, &cell, value);
}

static const wchar_t *const BOX[] = {
    0,     L"60",  L"60", L"430", L"265", L"Order",         L"3",
    L"1",  L"320", L"12", L"90",  0,      L"OK",            0,
    L"2",  L"320", L"38", L"90",  0,      L"Cancel",        0,
    L"6",  L"110", L"12", L"180", 0,      0,                L"Pie",
    L"5",  L"12",  L"14", 0,      0,      L"&Name:",        0,
    L"7",  L"110", L"38", L"60",  0,      0,                L"12",
    L"5",  L"12",  L"40", 0,      0,      L"Number:",       0,
    L"10", L"110", L"64", L"120", 0,      0,                L"R1C1",
    L"5",  L"12",  L"66", 0,      0,      L"Cell:",         0,
    L"14", L"12",  L"94", L"130", L"72",  L"Size",          0,
    L"11", 0,      0,     0,      0,      0,                L"2",
    L"12", 0,      0,     0,      0,      L"&Small",        0,
    L"12", 0,      0,     0,      0,      L"&Large",        0,
    L"13", L"160", L"102", 0,     0,      L"&Warm",         L"1",
    L"21", L"160", L"128", L"130", L"90", L"DialogAddinWays", L"2",
    L"15", L"12",  L"176", L"130", L"70", L"DialogAddinWays", L"3",
    L"6",  L"160", L"176", L"130", 0,     0,                0,
    L"16", L"160", L"198", L"130", L"50", L"DialogAddinWays", L"1",
};
#define ROWS ((int)(sizeof(BOX) / sizeof(*BOX) / 7))
static const wchar_t *const WAYS[] = {L"Bake", L"Broil", L"Fry", L"Saute"};

EXPORT int __stdcall AskOrder(void) {
    XLOPER12 box = table(ROWS, 7, BOX), ways = table(4, 1, WAYS), name = text(L"DialogAddinWays"), answer, status;
    int row;
    Excel12(xlfSetName, 0, 2, &name, &ways);
    status.xltype = xltypeInt;
    status.val.w = Excel12(xlfDialogBox, &answer, 1, &box);
    if (status.val.w != xlretSuccess) {
        write_cell(0, &status);
    } else if (answer.xltype != xltypeMulti) {
        write_cell(0, &answer);
    } else {
        for (row = 0; row < answer.val.array.rows; row++) write_cell(row, answer.val.array.lparray + row * 7 + 6);
    }
    if (status.val.w == xlretSuccess) Excel12(xlFree, 0, 1, &answer);
    Excel12(xlfSetName, 0, 1, &name);
    release(&box);
    release(&ways);
    release(&name);
    return 1;
}

/* Escape stays there until xlAbort(FALSE). What the three calls after it said goes into A1. */
EXPORT int __stdcall WaitForEscape(void) {
    XLOPER12 stop, again, clear, after, forget, sum;
    int turn;
    forget.xltype = xltypeBool;
    forget.val.xbool = 0;
    for (turn = 0; turn < 2000; turn++) {
        if (Excel12(xlAbort, &stop, 0) != xlretSuccess || stop.xltype != xltypeBool) return 0;
        if (stop.val.xbool) break;
        pause_a_while();
    }
    Excel12(xlAbort, &again, 0);
    Excel12(xlAbort, &clear, 1, &forget);
    Excel12(xlAbort, &after, 0);
    sum.xltype = xltypeInt;
    sum.val.w = 1000 * stop.val.xbool + 100 * again.val.xbool + 10 * clear.val.xbool + after.val.xbool;
    write_cell(0, &sum);
    return 1;
}

/* The same in a cell. */
EXPORT int __stdcall EscapeSeen(void) {
    XLOPER12 stop, again, clear, after, forget;
    forget.xltype = xltypeBool;
    forget.val.xbool = 0;
    Excel12(xlAbort, &stop, 0);
    Excel12(xlAbort, &again, 0);
    Excel12(xlAbort, &clear, 1, &forget);
    Excel12(xlAbort, &after, 0);
    return 1000 * stop.val.xbool + 100 * again.val.xbool + 10 * clear.val.xbool + after.val.xbool;
}

EXPORT int __stdcall AskTwice(void) {
    static const wchar_t *const QUESTIONS[] = {L"The first?", L"The second?"};
    XLOPER12 questions = table(1, 2, QUESTIONS), kind, answer;
    kind.xltype = xltypeInt;
    kind.val.w = 1;
    if (Excel12(xlcAlert, &answer, 2, &questions, &kind) == xlretSuccess && answer.xltype == xltypeMulti) {
        write_cell(0, answer.val.array.lparray);
        write_cell(1, answer.val.array.lparray + 1);
        Excel12(xlFree, 0, 1, &answer);
    }
    release(&questions);
    return 1;
}

static void add(LPXLOPER12 xll, const wchar_t *procedure, int kind) {
    XLOPER12 name = text(procedure), type = text(L"J"), list = text(L""), macro;
    macro.xltype = xltypeNum;
    macro.val.num = kind;
    Excel12(xlfRegister, 0, 6, xll, &name, &type, &name, &list, &macro);
    release(&name);
    release(&type);
    release(&list);
}

EXPORT int __stdcall xlAutoOpen(void) {
    static const wchar_t *const TOOLS[] = {
        L"211", L"AskOrder",      L"FALSE", L"TRUE", 0, L"Asks what to bake",         L"Order",       L"",
        L"0",   L"",              0,        0,       0, L"",                          L"",            L"",
        L"212", L"WaitForEscape", L"FALSE", L"TRUE", 0, L"Waits until you press Esc", L"Wait for Esc", L"",
        L"213", L"AskTwice",      L"FALSE", L"TRUE", 0, L"Asks two questions",        L"Ask twice",   L"",
    };
    XLOPER12 xll, name = text(L"Dialog add-in"), tools = table(4, 8, TOOLS), show;
    int answer;
    if (Excel12(xlGetName, &xll, 0) != xlretSuccess) return 0;
    add(&xll, L"AskOrder", 2);
    add(&xll, L"WaitForEscape", 2);
    add(&xll, L"AskTwice", 2);
    add(&xll, L"EscapeSeen", 1);
    Excel12(xlFree, 0, 1, &xll);
    show.xltype = xltypeBool;
    show.val.xbool = 1;
    answer = Excel12(xlfAddToolbar, 0, 2, &name, &tools);
    if (answer == xlretSuccess) answer = Excel12(xlcShowToolbar, 0, 2, &name, &show);
    release(&name);
    release(&tools);
    return answer == xlretSuccess;
}

EXPORT int __stdcall xlAutoClose(void) {
    XLOPER12 name = text(L"Dialog add-in");
    Excel12(xlfDeleteToolbar, 0, 1, &name);
    release(&name);
    return 1;
}
