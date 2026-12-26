/* A command as for Excel 2003: Excel4 calls, with references that name no sheet. */
#include "xlcall.h"
#include <string.h>

static LPXLOPER text(LPXLOPER x, char *room, const char *chars) {
    room[0] = (char)strlen(chars);
    memcpy(room + 1, chars, strlen(chars));
    x->xltype = xltypeStr;
    x->val.str = room;
    return x;
}
static LPXLOPER cell(LPXLOPER x, int row) {
    memset(x, 0, sizeof *x);
    x->xltype = xltypeSRef;
    x->val.sref.count = 1;
    x->val.sref.ref.rwFirst = x->val.sref.ref.rwLast = (unsigned short)(row - 1);
    x->val.sref.ref.colFirst = x->val.sref.ref.colLast = 1;
    return x;
}
EXPORT short WINAPI Old(void) {
    XLOPER at, value, where;
    char room[40];
    Excel4(xlSet, 0, 2, (LPXLOPER)cell(&at, 1), (LPXLOPER)text(&value, room, "caf\351"));
    Excel4(xlcFormula, 0, 2, (LPXLOPER)text(&value, room, "=1+1"), (LPXLOPER)cell(&at, 2));
    Excel4(xlcSelect, 0, 1, (LPXLOPER)cell(&at, 7));
    Excel4(xlfActiveCell, &where, 0);
    value.xltype = xltypeNum;
    value.val.num = where.xltype == xltypeSRef ? where.val.sref.ref.rwFirst + 1 : -1;
    Excel4(xlSet, 0, 2, (LPXLOPER)cell(&at, 3), (LPXLOPER)&value);
    return 1;
}
EXPORT int WINAPI xlAutoOpen(void) {
    XLOPER module, name, type, kind;
    char rooms[2][40];
    Excel4(xlGetName, &module, 0);
    kind.xltype = xltypeInt;
    kind.val.w = 2;
    text(&name, rooms[0], "Old");
    text(&type, rooms[1], "I");
    Excel4(xlfRegister, 0, 6, (LPXLOPER)&module, (LPXLOPER)&name, (LPXLOPER)&type, (LPXLOPER)&name, (LPXLOPER)0, (LPXLOPER)&kind);
    Excel4(xlFree, 0, 1, (LPXLOPER)&module);
    return 1;
}
