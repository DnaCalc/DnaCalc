/*
 * An add-in as for Excel 2003: it registers through Excel4, and its functions have the types C, D, F, G, K and O. Ask(n)
 * makes one call and says what came back.
 */
#include "xlcall.h"
#include <stdio.h>
#include <string.h>

static char said[300], rooms[8][260];
static int used;

static LPXLOPER text(LPXLOPER x, const char *chars) {
    char *room = rooms[used++ % 8];
    room[0] = (char)strlen(chars);
    memcpy(room + 1, chars, strlen(chars));
    x->xltype = xltypeStr;
    x->val.str = room;
    return x;
}
static LPXLOPER number(LPXLOPER x, double value) { x->xltype = xltypeNum; x->val.num = value; return x; }
static LPXLOPER area(LPXLOPER x, int first, int last, int column) {
    memset(x, 0, sizeof *x);
    x->xltype = xltypeSRef;
    x->val.sref.count = 1;
    x->val.sref.ref.rwFirst = (unsigned short)first;
    x->val.sref.ref.rwLast = (unsigned short)last;
    x->val.sref.ref.colFirst = x->val.sref.ref.colLast = (unsigned char)column;
    return x;
}
static void show(LPXLOPER x) {
    char *to = said + strlen(said);
    size_t room = sizeof said - strlen(said);
    switch (x->xltype) {
    case xltypeNum: snprintf(to, room, "num %g", x->val.num); break;
    case xltypeInt: snprintf(to, room, "int %d", x->val.w); break;
    case xltypeErr: snprintf(to, room, "err %d", x->val.err); break;
    case xltypeStr: snprintf(to, room, "str %d %02x", (unsigned char)x->val.str[0], (unsigned char)x->val.str[1]); break;
    case xltypeMulti: snprintf(to, room, "multi %dx%d", x->val.array.rows, x->val.array.columns); break;
    case xltypeSRef: snprintf(to, room, "sref %d %d", x->val.sref.ref.rwFirst, x->val.sref.ref.colFirst); break;
    case xltypeRef: snprintf(to, room, "ref"); break;
    default: snprintf(to, room, "type %x", x->xltype);
    }
}
static void call(int function, int count, LPXLOPER first, LPXLOPER second) {
    XLOPER result;
    LPXLOPER given[2];
    given[0] = first;
    given[1] = second;
    memset(&result, 0, sizeof result);
    snprintf(said, sizeof said, "%d ", Excel4v(function, &result, count, given));
    show(&result);
    if (result.xltype == xltypeStr || result.xltype == xltypeMulti) {
        snprintf(said + strlen(said), sizeof said - strlen(said), ", free %d ", Excel4(xlFree, 0, 1, (LPXLOPER)&result));
        show(&result);
    }
}
EXPORT char *WINAPI Ask(double which) {
    XLOPER a, b;
    switch ((int)which) {
    case 1: call(xlfSum, 2, number(&a, 1.5), number(&b, 2)); break;
    case 2: call(xlCoerce, 1, area(&a, 0, 0, 1), 0); break;
    case 3: call(xlCoerce, 1, area(&a, 0, 3, 0), 0); break;
    case 4: call(xlCoerce, 1, area(&a, 0, 3, 1), 0); break;
    case 5: call(xlCoerce, 2, number(&a, 2.5), number(&b, xltypeInt)); break;
    case 6: call(xlCoerce, 2, number(&a, 40000), number(&b, xltypeInt)); break;
    case 7: call(xlSheetNm, 1, area(&a, 0, 0, 0), 0); break;
    case 8: call(xlfCaller, 0, 0, 0); break;
    case 9: call(xlfRept, 2, text(&a, "k"), number(&b, 255)); break;
    case 10: call(xlfRept, 2, text(&a, "k"), number(&b, 256)); break;
    case 11: call(xlfIndirect, 1, text(&a, "A2"), 0); break;
    case 12: call(xlfIndirect, 1, text(&a, "A70000"), 0); break;
    case 13: call(xlfEvaluate, 1, text(&a, "SEQUENCE(65535)"), 0); break;
    case 14: call(xlfEvaluate, 1, text(&a, "SEQUENCE(65537)"), 0); break;
    case 15: call(xlfEvaluate, 1, text(&a, "A2"), 0); break;
    case 16: call(xlfEvaluate, 1, text(&a, "1+"), 0); break;
    case 17: call(xlfEvaluate, 1, text(&a, "UNICHAR(26085)"), 0); break;
    case 18: call(xlfUpper, 1, text(&a, "\351"), 0); break;
    case 19: call(xlfSum, 1, 0, 0); break;
    case 20: call(xlfSum | xlIntl, 1, number(&a, 3), 0); break;
    case 21: a.xltype = 0x20; call(xlfSum, 1, &a, 0); break;
    case 22: call(xlfActiveCell, 0, 0, 0); break;
    case 23: call(xlfSum, 256, 0, 0); break;
    case 24: snprintf(said, sizeof said, "%d", Excel4(xlfSum, 0, 1, (LPXLOPER)number(&a, 1))); break;
    }
    return said;
}
/* A result of Excel's own, which Excel frees. */
EXPORT LPXLOPER WINAPI Give(double any) {
    static XLOPER own;
    XLOPER a;
    (void)any;
    Excel4(xlfEvaluate, &own, 1, (LPXLOPER)text(&a, "SEQUENCE(2,2)*5"));
    own.xltype |= xlbitXLFree;
    return &own;
}
EXPORT char *WINAPI Chars(const char *own) { snprintf(said, sizeof said, "%zu %02x", strlen(own), (unsigned char)own[0]); return said; }
EXPORT char *WINAPI Counted(const unsigned char *own) { snprintf(said, sizeof said, "%d %02x", own[0], own[0] ? own[1] : 0); return said; }
EXPORT char *WINAPI Long(double count) {
    static char own[1000];
    if (count < 0) return 0;
    memset(own, 'c', sizeof own);
    own[(int)count] = 0;
    return own;
}
EXPORT unsigned char *WINAPI Short(double any) { static unsigned char own[] = "\003\351\200z"; (void)any; return own; }
EXPORT void WINAPI Fill(char *own) { memset(own, 'q', 255); own[255] = 0; }
EXPORT void WINAPI Tally(unsigned char *own) { own[1] = (unsigned char)('0' + own[0]); own[0] = 1; }
EXPORT char *WINAPI Grid(FP *own) { snprintf(said, sizeof said, "%dx%d %g", own->rows, own->columns, own->array[0]); return said; }
EXPORT FP *WINAPI Made(double any) {
    static struct { unsigned short rows, columns; double array[6]; } own = {2, 3, {1, 2, 3, 4, 5, 6}};
    (void)any;
    return (FP *)&own;
}
EXPORT void WINAPI Shrink(FP *own) { own->array[0] = 50; own->rows = 1; }
EXPORT char *WINAPI Three(double before, unsigned short *rows, unsigned short *columns, double *own, double behind) {
    snprintf(said, sizeof said, "%g %dx%d %g %g", before, *rows, *columns, own[*rows * *columns - 1], behind);
    return said;
}
EXPORT void WINAPI Cut(double any, unsigned short *rows, unsigned short *columns, double *own) { (void)any; (void)columns; own[0] = 60; *rows = 1; }

EXPORT int WINAPI xlAutoOpen(void) {
    static const char *functions[][3] = {{"Ask", "CB"}, {"Give", "PB"}, {"Chars", "CC"}, {"Chars", "CF", "CharsF"}, {"Counted", "CD"},
        {"Counted", "CG", "CountedG"}, {"Long", "CB"}, {"Short", "DB"}, {"Fill", "1F"}, {"Tally", "1G"}, {"Grid", "CK"}, {"Made", "KB"},
        {"Shrink", "1K"}, {"Three", "CBOB"}, {"Cut", "2BO"}};
    XLOPER module, name, type, shown;
    size_t i;
    Excel4(xlGetName, &module, 0);
    for (i = 0; i < sizeof functions / sizeof *functions; i++) {
        text(&name, functions[i][0]);
        text(&type, functions[i][1]);
        text(&shown, functions[i][2] ? functions[i][2] : functions[i][0]);
        Excel4(xlfRegister, 0, 4, (LPXLOPER)&module, (LPXLOPER)&name, (LPXLOPER)&type, (LPXLOPER)&shown);
    }
    Excel4(xlFree, 0, 1, (LPXLOPER)&module);
    return 1;
}
