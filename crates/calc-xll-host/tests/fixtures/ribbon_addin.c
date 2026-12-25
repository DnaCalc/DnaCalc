/* A ribbon tab of an add-in in C (xlDnaRibbon), and a menu of Excel's old menu bar. What the person did last goes into A1. */
#include "xlcall.h"
#include <stdlib.h>
#include <string.h>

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

static void write_active(LPXLOPER12 value) {
    XLOPER12 cell;
    if (Excel12(xlfActiveCell, &cell, 0) != xlretSuccess) return;
    Excel12(xlSet, 0, 2, &cell, value);
    Excel12(xlFree, 0, 1, &cell);
}

static int show(const wchar_t *xml) {
    XLOPER12 ribbon = text(xml), command = text(L"RibbonEvent");
    int answer = Excel12(xlDnaRibbon, 0, 2, &ribbon, &command);
    free(ribbon.val.str);
    free(command.val.str);
    return answer;
}

#define TAB(GO)                                                                                               \
    L"<customUI xmlns='http://schemas.microsoft.com/office/2009/07/customui'><ribbon><tabs>"                  \
    L"<tab id='orders' label='Orders'><group id='work' label='Work'>"                                         \
    L"<button id='go' size='large' tag='t1' onAction='OnGo' label='" GO L"'/>"                                \
    L"<toggleButton id='on' label='Follow' onAction='OnFollow'/>"                                             \
    L"<dropDown id='day' label='Day' onAction='OnDay'><item id='mon' label='Monday'/><item id='tue' label='Tuesday'/></dropDown>" \
    L"</group></tab></tabs></ribbon></customUI>"

/* DNA Calc runs this after each thing the person does on the tab. */
EXPORT int __stdcall RibbonEvent(void) {
    XLOPER12 event;
    while (Excel12(xlDnaRibbon, &event, 0) == xlretSuccess && event.xltype == xltypeStr && event.val.str[0]) {
        write_active(&event);
        Excel12(xlFree, 0, 1, &event);
    }
    show(TAB(L"Go again"));
    return 1;
}

EXPORT int __stdcall FromMenu(void) {
    XLOPER12 said = text(L"from the menu");
    write_active(&said);
    free(said.val.str);
    return 1;
}

static void add(LPXLOPER12 xll, const wchar_t *procedure) {
    XLOPER12 name = text(procedure), type = text(L"J"), list = text(L""), macro;
    macro.xltype = xltypeNum;
    macro.val.num = 2;
    Excel12(xlfRegister, 0, 6, xll, &name, &type, &name, &list, &macro);
    free(name.val.str);
    free(type.val.str);
    free(list.val.str);
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 xll, bar, menu, cells[4];
    if (Excel12(xlGetName, &xll, 0) != xlretSuccess) return 0;
    add(&xll, L"RibbonEvent");
    add(&xll, L"FromMenu");
    Excel12(xlFree, 0, 1, &xll);
    bar.xltype = xltypeNum;
    bar.val.num = 1;
    cells[0] = text(L"&Orders menu");
    cells[1].xltype = xltypeNil;
    cells[2] = text(L"&Say it");
    cells[3] = text(L"FromMenu");
    menu.xltype = xltypeMulti;
    menu.val.array.rows = menu.val.array.columns = 2;
    menu.val.array.lparray = cells;
    Excel12(xlfAddMenu, 0, 2, &bar, &menu);
    return show(TAB(L"Go")) == xlretSuccess;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
