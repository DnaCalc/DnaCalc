/*
 * Functions with the types P and R, and a few of the newer types: they take and return the XLOPER of Excel 2003. Seen(x) and SeenRef(x) say what they
 * got, Back(n) returns one of several results, and Freed() counts what came back to xlAutoFree.
 */
#include "xlcall.h"
#include <stdio.h>
#include <string.h>

static int freed = 0;

static XLOPER12 *text(XLOPER12 *oper, XCHAR *room, const char *chars) {
    size_t length = strlen(chars), i;
    room[0] = (XCHAR)length;
    for (i = 0; i < length; i++) room[i + 1] = (unsigned char)chars[i];
    oper->xltype = xltypeStr;
    oper->val.str = room;
    return oper;
}

static LPXLOPER12 seen(LPXLOPER x) {
    static XLOPER12 back;
    static XCHAR room[300];
    char said[300];
    switch (x->xltype) {
    case xltypeNum: snprintf(said, sizeof said, "num %g", x->val.num); break;
    case xltypeStr: snprintf(said, sizeof said, "str %d %02x", (unsigned char)x->val.str[0], (unsigned char)x->val.str[1]); break;
    case xltypeErr: snprintf(said, sizeof said, "err %d", x->val.err); break;
    case xltypeMulti: snprintf(said, sizeof said, "multi %dx%d, last %d", x->val.array.rows, x->val.array.columns,
                               x->val.array.lparray[x->val.array.rows * x->val.array.columns - 1].xltype); break;
    case xltypeSRef: snprintf(said, sizeof said, "sref %d-%d %d-%d", x->val.sref.ref.rwFirst, x->val.sref.ref.rwLast, x->val.sref.ref.colFirst, x->val.sref.ref.colLast); break;
    case xltypeRef: snprintf(said, sizeof said, "ref %d, second %d-%d %d-%d", x->val.mref.lpmref->count, x->val.mref.lpmref->reftbl[1].rwFirst,
                             x->val.mref.lpmref->reftbl[1].rwLast, x->val.mref.lpmref->reftbl[1].colFirst, x->val.mref.lpmref->reftbl[1].colLast); break;
    default: snprintf(said, sizeof said, "type %d", x->xltype);
    }
    return text(&back, room, said);
}
EXPORT LPXLOPER12 WINAPI Seen(LPXLOPER x) { return seen(x); }
EXPORT LPXLOPER12 WINAPI SeenRef(LPXLOPER x) { return seen(x); }

EXPORT LPXLOPER WINAPI Back(double which) {
    static XLOPER back, cells[4];
    static char accents[] = "\004\351\200\223\377";
    int i;
    memset(&back, 0, sizeof back);
    switch ((int)which) {
    case 1: back.xltype = xltypeNum | xlbitDLLFree; back.val.num = 8; break;
    case 2: back.xltype = xltypeStr; back.val.str = accents; break;
    case 3: back.xltype = xltypeErr; back.val.err = 32; break;
    case 4: back.xltype = xltypeInt; back.val.w = -7; break;
    case 5:
        for (i = 0; i < 4; i++) { cells[i].xltype = xltypeNum; cells[i].val.num = i + 1; }
        back.xltype = xltypeMulti; back.val.array.lparray = cells; back.val.array.rows = 2; back.val.array.columns = 2;
        break;
    case 6: back.xltype = xltypeSRef; back.val.sref.count = 1; break;
    case 7: back.xltype = xltypeFlow; break;
    default: return 0;
    }
    return &back;
}
/* What a function of the newer types gets: XLOPER12, int, short, unsigned short and double. */
static LPXLOPER12 said(const char *what, double number) {
    static XLOPER12 back;
    static XCHAR room[60];
    char chars[60];
    snprintf(chars, sizeof chars, "%s %.12g", what, number);
    return text(&back, room, chars);
}
EXPORT LPXLOPER12 WINAPI Any(LPXLOPER12 x) {
    LPXLOPER12 last = x->xltype == xltypeMulti ? x->val.array.lparray + x->val.array.rows * x->val.array.columns - 1 : x;
    return last->xltype == xltypeErr ? said(last == x ? "err" : "last err", last->val.err) : said("type", x->xltype);
}
EXPORT LPXLOPER12 WINAPI Whole(int x) { return said("int", x); }
EXPORT LPXLOPER12 WINAPI Half(short x) { return said("short", x); }
EXPORT LPXLOPER12 WINAPI Bare(unsigned short x) { return said("ushort", x); }
EXPORT LPXLOPER12 WINAPI Real(double x) { return said("double", x); }
EXPORT LPXLOPER12 WINAPI Strange(double any) { static XLOPER12 back; back.xltype = 0x200; back.val.num = any; return &back; }
EXPORT void WINAPI Change(LPXLOPER x) { x->xltype = xltypeNum; x->val.num = 77; }
EXPORT double WINAPI Freed(double any) { return freed + 0 * any; }
EXPORT void WINAPI xlAutoFree(LPXLOPER x) { if (x->val.num == 8) freed++; }

EXPORT int WINAPI xlAutoOpen(void) {
    static const char *functions[][2] = {{"Seen", "QP"}, {"SeenRef", "QR"}, {"Back", "PB"}, {"Change", "1P"}, {"Freed", "BB!"},
                                         {"Any", "QQ"}, {"Whole", "QJ"}, {"Half", "QI"}, {"Bare", "QH"}, {"Real", "QB"}, {"Strange", "QB"}};
    XLOPER12 module, name, type;
    XCHAR rooms[2][20];
    size_t i;
    Excel12(xlGetName, &module, 0);
    for (i = 0; i < sizeof functions / sizeof *functions; i++) {
        text(&name, rooms[0], functions[i][0]);
        text(&type, rooms[1], functions[i][1]);
        Excel12(xlfRegister, 0, 4, &module, &name, &type, &name);
    }
    Excel12(xlFree, 0, 1, &module);
    return 1;
}
