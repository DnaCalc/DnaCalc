/*
 * An add-in for the page's own tests. page_xll.wasm is this file, built with Emscripten (LLVM 24):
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

/* One call on Excel's object model (xlDnaObject). `kinds` names the type of each argument, or is empty. The answer
 * is an array whose first row has its type and its value. */
static int object_call(double target, const wchar_t *member, const wchar_t *how, const wchar_t *kinds,
                       LPXLOPER12 first, LPXLOPER12 second, LPXLOPER12 answer) {
    XCHAR buffers[3][32];
    XLOPER12 parts[4];
    LPXLOPER12 all[6] = {&parts[0], &parts[1], &parts[2], &parts[3], first, second};
    parts[0] = number(target);
    parts[1] = text(member, buffers[0]);
    parts[2] = text(how, buffers[1]);
    parts[3] = text(kinds, buffers[2]);
    if (Excel12v(xlDnaObject, answer, 4 + (first != 0) + (second != 0), all) != xlretSuccess) return 0;
    return answer->xltype != 0 && answer->val.array.lparray[0].val.str[1] != 'x';
}

/* The number an object answer holds, after which the answer is freed. */
static double held(LPXLOPER12 answer) {
    double object = answer->val.array.lparray[1].val.num;
    Excel12(xlFree, 0, 1, answer);
    return object;
}

/* A command: G1:G3 becomes 1, 4, 9 and H1 the sum of their squares, by a function of this add-in that calculates
 * while the command runs. What H1 shows then goes one higher into H2 with xlSet. */
EXPORT int __stdcall FillSquares(void) {
    XCHAR buffers[2][32];
    XLOPER12 answer, cells[3], squares, where, formula, sheet, target, value;
    double app, range;
    int index;
    where = text(L"G1:G3", buffers[0]);
    if (!object_call(0, L"ActiveSheet", L"get", L"", 0, 0, &answer)) return 0;
    app = held(&answer);
    if (!object_call(app, L"Range", L"get", L"", &where, 0, &answer)) return 0;
    range = held(&answer);
    for (index = 0; index < 3; index++) cells[index] = number((index + 1.) * (index + 1.));
    squares.xltype = xltypeMulti;
    squares.val.array.lparray = cells;
    squares.val.array.rows = 3;
    squares.val.array.columns = 1;
    if (!object_call(range, L"Value2", L"put", L"a1,1", &squares, 0, &answer)) return 0;
    Excel12(xlFree, 0, 1, &answer);
    value = number(range);
    object_call(0, L"", L"release", L"", &value, 0, &answer);
    Excel12(xlFree, 0, 1, &answer);

    where = text(L"H1", buffers[0]);
    if (!object_call(app, L"Range", L"get", L"", &where, 0, &answer)) return 0;
    range = held(&answer);
    formula = text(L"=PAGE.SUMOFSQUARES(G1:G3)", buffers[1]);
    if (!object_call(range, L"Formula", L"put", L"", &formula, 0, &answer)) return 0;
    Excel12(xlFree, 0, 1, &answer);
    if (!object_call(range, L"Value2", L"get", L"", 0, 0, &answer)) return 0;
    value = number(answer.val.array.lparray[1].val.num + 1);
    Excel12(xlFree, 0, 1, &answer);

    if (Excel12(xlSheetId, &sheet, 0) != xlretSuccess) return 0;
    {
        XLMREF12 area = {1, {{1, 1, 7, 7}}};
        target.xltype = xltypeRef;
        target.val.mref.lpmref = &area;
        target.val.mref.idSheet = sheet.val.mref.idSheet;
        return Excel12(xlSet, 0, 2, &target, &value) == xlretSuccess;
    }
}

static int presses;
/* What stands in the pane's box, as the form's JSON writes it. */
static wchar_t cells[100];

static size_t append(wchar_t *all, size_t at, const wchar_t *more) {
    size_t length = xlcall_wcslen(more);
    memcpy(all + at, more, (length + 1) * sizeof(wchar_t));
    return at + length;
}

/* Shows a form in the task pane "Orders" (xlDnaPane): what was pressed how often, a box that takes cells and a button. */
EXPORT int __stdcall ShowOrders(void) {
    static wchar_t form[600];
    size_t end = append(form, 0, L"{\"title\":\"Orders\",\"width\":200,\"height\":120,\"controls\":["
        L"{\"id\":\"said\",\"kind\":\"label\",\"place\":[8,8,180,12],\"caption\":\"Saved 0\"},"
        L"{\"id\":\"customer\",\"kind\":\"text\",\"place\":[8,26,180,17],\"picks\":\"formula\",\"value\":\"");
    end = append(form, end, cells);
    append(form, end, L"\"},{\"id\":\"save\",\"kind\":\"button\",\"place\":[8,50,60,20],\"caption\":\"Save\"}]}");
    XCHAR buffers[3][32], json[600];
    XLOPER12 parts[4], answer;
    size_t at;
    for (at = 0; form[at]; at++)
        if (!memcmp(form + at, L"Saved ", 6 * sizeof(wchar_t))) form[at + 6] = (wchar_t)(L'0' + presses);
    parts[0] = text(L"Orders", buffers[0]);
    parts[1] = text(L"Orders", buffers[1]);
    parts[2] = text(form, json);
    parts[3] = text(L"OrdersEvent", buffers[2]);
    return Excel12(xlDnaPane, &answer, 4, &parts[0], &parts[1], &parts[2], &parts[3]) == xlretSuccess;
}

/* Each run docks the pane "Orders" at the next side. */
EXPORT int __stdcall DockOrders(void) {
    static const wchar_t *const places[] = {
        L"place:{\"dock\":\"left\",\"width\":150}", L"place:{\"dock\":\"top\",\"height\":90}", L"place:{\"dock\":\"bottom\"}",
        L"place:{\"dock\":\"right\",\"width\":150}"};
    static int next = 0;
    XCHAR buffers[3][32], json[100];
    XLOPER12 parts[4], answer;
    parts[0] = text(L"Orders", buffers[0]);
    parts[1] = text(L"Orders", buffers[1]);
    parts[2] = text(places[next++ % 4], json);
    parts[3] = text(L"OrdersEvent", buffers[2]);
    return Excel12(xlDnaPane, &answer, 4, &parts[0], &parts[1], &parts[2], &parts[3]) == xlretSuccess;
}

/* DNA Calc runs this after each thing the person does in the pane. A click on Save writes how many there were into
 * G5 and shows it in the form. Where the person has put the pane goes into G8. */
EXPORT int __stdcall OrdersEvent(void) {
    XCHAR buffer[32];
    XLOPER12 name = text(L"Orders", buffer), event, sheet, target, value;
    XLMREF12 area = {1, {{4, 4, 6, 6}}}, placed = {1, {{7, 7, 6, 6}}};
    int more = 1;
    if (Excel12(xlSheetId, &sheet, 0) != xlretSuccess) return 0;
    target.xltype = xltypeRef;
    target.val.mref.idSheet = sheet.val.mref.idSheet;
    while (more && Excel12(xlDnaPane, &event, 1, &name) == xlretSuccess) {
        XCHAR at;
        more = event.val.str[0] > 0;
        /* {"event":"pressed","id":"save"} */
        for (at = 1; at + 7 <= event.val.str[0]; at++) {
            if (!memcmp(event.val.str + at, L"pressed", 7 * sizeof(wchar_t))) presses++;
            /* {"event":"changed","id":"customer","value":"=$A$1"} */
            if (!memcmp(event.val.str + at, L"\"value\":\"", 9 * sizeof(wchar_t))) {
                XCHAR from = at + 9, length = 0;
                while (from + length < event.val.str[0] && length < 99 && event.val.str[from + length] != L'"') length++;
                memcpy(cells, event.val.str + from, length * sizeof(wchar_t));
                cells[length] = 0;
            }
            /* {"event":"placed","visible":true,"dock":"left",...} */
            if (memcmp(event.val.str + at, L"\"placed", 7 * sizeof(wchar_t))) continue;
            target.val.mref.lpmref = &placed;
            Excel12(xlSet, 0, 2, &target, &event);
        }
        Excel12(xlFree, 0, 1, &event);
    }
    target.val.mref.lpmref = &area;
    value = number(presses);
    return Excel12(xlSet, 0, 2, &target, &value) == xlretSuccess && ShowOrders();
}

static int show_web(const wchar_t *content) {
    XCHAR buffers[3][32], page[700];
    XLOPER12 parts[4], answer;
    parts[0] = text(L"Web", buffers[0]);
    parts[1] = text(L"Web", buffers[1]);
    parts[2] = text(content, page);
    parts[3] = text(L"WebEvent", buffers[2]);
    return Excel12(xlDnaPane, &answer, 4, &parts[0], &parts[1], &parts[2], &parts[3]) == xlretSuccess;
}

/* Shows a web page in the task pane "Web". Its script says whether it can reach the page around it, storage and the
 * network, and then what it hears. */
EXPORT int __stdcall ShowWeb(void) {
    return show_web(L"html:<!doctype html><p id=\"heard\">...</p><script>"
        L"const tried = f => { try { f(); return 'open'; } catch { return 'sealed'; } };"
        L"chrome.webview.addEventListener('message', ({data}) => { heard.textContent = data.say; chrome.webview.postMessage('heard ' + data.say); });"
        L"fetch('/').then(() => 'open', () => 'sealed').then(net => chrome.webview.postMessage(['ready', tried(() => parent.document.body),"
        L" tried(() => localStorage.length), net].join(' ')));</script>");
}

/* Each event goes into column G, from G6 on. The first is answered with a text for the page. */
EXPORT int __stdcall WebEvent(void) {
    static int row = 5;
    XCHAR buffer[32];
    XLOPER12 name = text(L"Web", buffer), event, sheet, target;
    if (Excel12(xlSheetId, &sheet, 0) != xlretSuccess) return 0;
    while (Excel12(xlDnaPane, &event, 1, &name) == xlretSuccess) {
        int more = event.val.str[0] > 0;
        XLMREF12 area = {1, {{row, row, 6, 6}}};
        target.xltype = xltypeRef;
        target.val.mref.lpmref = &area;
        target.val.mref.idSheet = sheet.val.mref.idSheet;
        if (more) Excel12(xlSet, 0, 2, &target, &event);
        Excel12(xlFree, 0, 1, &event);
        if (!more) return 1;
        if (row++ == 5 && !show_web(L"message:{\"say\":\"hello\"}")) return 0;
    }
    return 0;
}

EXPORT void __stdcall xlAutoFree12(LPXLOPER12 oper) {
    if ((oper->xltype & 0x0fff) == xltypeStr) free(oper->val.str);
    free(oper);
}

static int register_kind(LPXLOPER12 file, const wchar_t *procedure, const wchar_t *types, const wchar_t *name,
                         const wchar_t *arguments, double kind) {
    XCHAR buffers[4][64];
    XLOPER12 parts[5], id;
    LPXLOPER12 all[6] = {file, &parts[0], &parts[1], &parts[2], &parts[3], &parts[4]};
    parts[0] = text(procedure, buffers[0]);
    parts[1] = text(types, buffers[1]);
    parts[2] = text(name, buffers[2]);
    parts[3] = text(arguments, buffers[3]);
    parts[4] = number(kind);
    return Excel12v(xlfRegister, &id, 6, all) == xlretSuccess && id.xltype == xltypeNum;
}

static int register_function(LPXLOPER12 file, const wchar_t *procedure, const wchar_t *types, const wchar_t *name,
                             const wchar_t *arguments) {
    return register_kind(file, procedure, types, name, arguments, 1);
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 file;
    int ok;
    if (Excel12(xlGetName, &file, 0) != xlretSuccess) return 0;
    ok = register_function(&file, L"Hypotenuse", L"BBB", L"PAGE.HYPOTENUSE", L"a,b") &&
         register_function(&file, L"SumOfSquares", L"QU", L"PAGE.SUMOFSQUARES", L"cells") &&
         register_function(&file, L"CallerSheet", L"Q", L"PAGE.CALLERSHEET", L"") &&
         register_function(&file, L"Diagonal", L"BB", L"PAGE.DIAGONAL", L"side") &&
         register_function(&file, L"Twice", L">BX", L"PAGE.TWICE", L"value") &&
         register_kind(&file, L"FillSquares", L"J", L"FillSquares", L"", 2) &&
         register_kind(&file, L"ShowOrders", L"J", L"ShowOrders", L"", 2) &&
         register_kind(&file, L"DockOrders", L"J", L"DockOrders", L"", 2) &&
         register_kind(&file, L"OrdersEvent", L"J", L"OrdersEvent", L"", 2) &&
         register_kind(&file, L"ShowWeb", L"J", L"ShowWeb", L"", 2) &&
         register_kind(&file, L"WebEvent", L"J", L"WebEvent", L"", 2);
    Excel12(xlFree, 0, 1, &file);
    return ok;
}

EXPORT int __stdcall xlAutoClose(void) { return 1; }
