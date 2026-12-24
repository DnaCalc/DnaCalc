/* A program with a task pane of its own, in place of Excel: Windows' ATL puts the control into a window beside
   a field that stands for the sheet. It says on its output what the form tells, and closes after argv[1] seconds.
   x86_64-w64-mingw32-gcc -municode container.c -o container.exe -lole32 -loleaut32 -luuid */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <stdio.h>

typedef void(WINAPI *Told)(void *, const wchar_t *);
typedef HRESULT(WINAPI *Create)(Told, void *, IUnknown **);
typedef HRESULT(WINAPI *Show)(IUnknown *, const wchar_t *, BSTR *);
typedef HRESULT(WINAPI *Attach)(IUnknown *, HWND, IUnknown **);
static Show show;
static IUnknown *control;
static int presses, wide = 200, tall = 300;
static wchar_t said[400] = L"Nothing saved yet";

static void draw(void) {
    static wchar_t form[4000];
    BSTR why = NULL;
    swprintf(form, 4000,
        L"{\"title\":\"Order\",\"width\":%d,\"height\":%d,\"controls\":["
        L"{\"id\":\"who\",\"kind\":\"label\",\"place\":[8,8,%d,12],\"caption\":\"Customer\",\"key\":\"u\"},"
        L"{\"id\":\"customer\",\"kind\":\"text\",\"place\":[8,21,%d,17],\"value\":\"Contoso\"},"
        L"{\"id\":\"unit\",\"kind\":\"drop\",\"place\":[8,44,%d,17],\"items\":[\"Box\",\"Each\",\"Pallet\"],\"value\":0},"
        L"{\"id\":\"rush\",\"kind\":\"check\",\"place\":[8,66,%d,15],\"caption\":\"Rush order\"},"
        L"{\"id\":\"lines\",\"kind\":\"list\",\"place\":[8,86,%d,%d],\"columns\":[60,60],"
        L"\"items\":[[\"Bolts\",\"120\"],[\"Nuts\",\"80\"],[\"Washers\",\"300\"]],\"value\":1},"
        L"{\"id\":\"save\",\"kind\":\"button\",\"place\":[8,%d,60,20],\"caption\":\"Save\",\"default\":true},"
        L"{\"id\":\"said\",\"kind\":\"label\",\"wrap\":true,\"bold\":true,\"place\":[76,%d,%d,24],\"caption\":\"%ls\"}]}",
        wide, tall, wide - 16, wide - 16, wide - 16, wide - 16, wide - 16, tall - 122, tall - 28, tall - 28, wide - 84, said);
    HRESULT hr = show(control, form, &why);
    if (hr != S_OK) wprintf(L"refused %08lx %ls\n", hr, why ? why : L"");
    SysFreeString(why);
}

static void WINAPI told(void *context, const wchar_t *event) {
    const wchar_t *at;
    wprintf(L"%ls\n", event);
    fflush(stdout);
    if (wcsstr(event, L"\"resized\"")) {
        if ((at = wcsstr(event, L"\"width\":"))) wide = (int)wcstod(at + 8, NULL);
        if ((at = wcsstr(event, L"\"height\":"))) tall = (int)wcstod(at + 9, NULL);
        draw();
    } else if (wcsstr(event, L"\"pressed\"")) {
        swprintf(said, 400, L"Saved %d", ++presses);
        draw();
    }
}

static HWND sheet, pane, status, ribbon;
static LRESULT CALLBACK frame(HWND h, UINT m, WPARAM w, LPARAM l) {
    if (m == WM_SIZE && pane) {
        int x = LOWORD(l), y = HIWORD(l);
        MoveWindow(sheet, 0, 0, x - 290, y, TRUE);
        MoveWindow(pane, x - 280, 0, 280, y, TRUE);
    }
    if (m == WM_SETFOCUS) SetFocus(sheet);
    if (m == WM_DESTROY || m == WM_TIMER) { PostQuitMessage(0); return 0; }
    return DefWindowProcW(h, m, w, l);
}

int wmain(int count, wchar_t **words) {
    OleInitialize(NULL);
    HMODULE library = LoadLibraryW(L"CalcFormsPane.dll"), atl = LoadLibraryW(L"atl.dll");
    Create create = (Create)(void *)GetProcAddress(library, "CalcFormsPaneCreate");
    show = (Show)(void *)GetProcAddress(library, "CalcFormsPaneShow");
    ((BOOL(WINAPI *)(void))(void *)GetProcAddress(atl, "AtlAxWinInit"))();
    Attach attach = (Attach)(void *)GetProcAddress(atl, "AtlAxAttachControl");
    WNDCLASSW class = {0};
    class.lpfnWndProc = frame;
    class.lpszClassName = L"XLMAIN";
    class.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    RegisterClassW(&class);
    HWND top = CreateWindowW(L"XLMAIN", L"Container", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE, 20, 20, 640, 460, 0, 0, 0, 0);
    // As in Excel, F6 goes from the pane by the status bar and the ribbon to the sheet.
    WNDCLASSW cells;
    GetClassInfoW(NULL, L"EDIT", &cells);
    cells.lpszClassName = L"EXCEL7";
    cells.hInstance = GetModuleHandleW(NULL);
    RegisterClassW(&cells);
    status = CreateWindowW(L"EDIT", L"", WS_CHILD, 0, 0, 1, 1, top, 0, 0, 0);
    ribbon = CreateWindowW(L"EDIT", L"", WS_CHILD, 0, 0, 1, 1, top, 0, 0, 0);
    sheet = CreateWindowW(L"EXCEL7", L"The sheet", WS_CHILD | WS_VISIBLE | ES_MULTILINE, 0, 0, 340, 420, top, 0, 0, 0);
    DWORD from = GetTickCount();
    HRESULT hr = create(told, NULL, &control);
    wprintf(L"create %08lx\n", hr);
    if (hr) return 1;
    draw();
    wprintf(L"first form after %lu ms\n", GetTickCount() - from);
    pane = CreateWindowW(L"STATIC", L"", WS_CHILD | WS_VISIBLE, 350, 0, 280, 420, top, 0, 0, 0);
    IUnknown *container = NULL;
    hr = attach(control, pane, &container);
    wprintf(L"attach %08lx\n", hr);
    RECT r;
    GetClientRect(top, &r);
    SendMessageW(top, WM_SIZE, 0, MAKELPARAM(r.right, r.bottom));
    IOleInPlaceActiveObject *active = NULL;
    IUnknown_QueryInterface(control, &IID_IOleInPlaceActiveObject, (void **)&active);
    SetFocus(sheet);
    SetTimer(top, 1, 1000 * (count > 1 ? _wtoi(words[1]) : 60), NULL);
    fflush(stdout);
    MSG message;
    while (GetMessageW(&message, NULL, 0, 0) > 0) {
        if (message.message >= WM_KEYFIRST && message.message <= WM_KEYLAST
            && IOleInPlaceActiveObject_TranslateAccelerator(active, &message) == S_OK) continue;
        if (message.message == WM_KEYDOWN && message.wParam == VK_F6) {
            HWND focus = GetFocus();
            wprintf(L"F6\n");
            SetFocus(focus == status ? ribbon : focus == ribbon ? sheet : status);
            continue;
        }
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    IOleInPlaceActiveObject_Release(active);
    DestroyWindow(pane);
    if (container) IUnknown_Release(container);
    wprintf(L"left %lu\n", IUnknown_Release(control));
    OleUninitialize();
    wprintf(L"end\n");
    return 0;
}
