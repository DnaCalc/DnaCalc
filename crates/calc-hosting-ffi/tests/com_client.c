/* DnaCalc.Application as a C client of COM meets it (dc-nqe35): the registration, late binding, the type library,
   the interfaces' own tables, events, errors and the end of the application. It is built and run on Windows:

       cl com_client.c ole32.lib oleaut32.lib uuid.lib advapi32.lib
       com_client C:\path\dnacalc.dll

   It registers the library for the current user and takes the registration back. It ends with 0 when all is right. */
#define COBJMACROS
#define _CRT_SECURE_NO_WARNINGS
#include <windows.h>
#include <ole2.h>
#include <olectl.h>
#include <stdio.h>
#include <wchar.h>

static int failures;

static void check(int right, const char *what) {
    printf("%s %s\n", right ? "ok  " : "FAIL", what);
    if (!right) failures++;
}

typedef HRESULT(STDAPICALLTYPE *Entry)(void);

static HRESULT entry(HMODULE library, const char *name) {
    Entry call = (Entry)(void (*)(void))GetProcAddress(library, name);
    return call ? call() : E_NOTIMPL;
}

static VARIANT text(const wchar_t *value) {
    VARIANT v;
    VariantInit(&v);
    v.vt = VT_BSTR;
    v.bstrVal = SysAllocString(value);
    return v;
}
static VARIANT number(double value) {
    VARIANT v;
    VariantInit(&v);
    v.vt = VT_R8;
    v.dblVal = value;
    return v;
}
static VARIANT truth(int value) {
    VARIANT v;
    VariantInit(&v);
    v.vt = VT_BOOL;
    v.boolVal = value ? VARIANT_TRUE : VARIANT_FALSE;
    return v;
}

static EXCEPINFO last;

/* One late-bound call. It frees the arguments, which are given in the order they are written. */
static HRESULT invoke(IDispatch *object, const wchar_t *name, WORD how, VARIANT *answer, int count, ...) {
    VARIANT args[4];
    DISPID id, put = DISPID_PROPERTYPUT;
    DISPPARAMS given = {args, NULL, (UINT)count, 0};
    LPOLESTR names = (LPOLESTR)name;
    va_list list;
    va_start(list, count);
    for (int i = count - 1; i >= 0; i--) args[i] = va_arg(list, VARIANT);
    va_end(list);
    HRESULT status = IDispatch_GetIDsOfNames(object, &IID_NULL, &names, 1, LOCALE_USER_DEFAULT, &id);
    if (answer) VariantInit(answer);
    if (SUCCEEDED(status)) {
        if (how == DISPATCH_PROPERTYPUT) {
            given.rgdispidNamedArgs = &put;
            given.cNamedArgs = 1;
        }
        SysFreeString(last.bstrDescription);
        SysFreeString(last.bstrSource);
        ZeroMemory(&last, sizeof last);
        status = IDispatch_Invoke(object, id, &IID_NULL, LOCALE_USER_DEFAULT, how, &given, answer, &last, NULL);
    }
    for (int i = 0; i < count; i++) VariantClear(&args[i]);
    return status;
}
#define GET (DISPATCH_PROPERTYGET | DISPATCH_METHOD)

static IDispatch *object(IDispatch *from, const wchar_t *name) {
    VARIANT v;
    if (FAILED(invoke(from, name, GET, &v, 0)) || v.vt != VT_DISPATCH) return NULL;
    return v.pdispVal;
}
static IDispatch *range(IDispatch *sheet, const wchar_t *address) {
    VARIANT v;
    if (FAILED(invoke(sheet, L"Range", GET, &v, 1, text(address))) || v.vt != VT_DISPATCH) return NULL;
    return v.pdispVal;
}
static void put(IDispatch *sheet, const wchar_t *address, VARIANT value) {
    IDispatch *cells = range(sheet, address);
    if (!cells || FAILED(invoke(cells, L"Value", DISPATCH_PROPERTYPUT, NULL, 1, value))) check(0, "a value is entered");
    if (cells) IDispatch_Release(cells);
}
static double value(IDispatch *sheet, const wchar_t *address) {
    VARIANT v;
    double n = -1;
    IDispatch *cells = range(sheet, address);
    if (cells && SUCCEEDED(invoke(cells, L"Value2", GET, &v, 0)) && v.vt == VT_R8) n = v.dblVal;
    if (cells) IDispatch_Release(cells);
    return n;
}
static int count(IDispatch *books) {
    VARIANT v;
    return SUCCEEDED(invoke(books, L"Count", GET, &v, 0)) && v.vt == VT_I4 ? (int)v.lVal : -1;
}

/* A sink for the application's events: it counts them by number. */
typedef struct {
    IDispatch face;
    LONG references;
    int heard, changes;
} Sink;
static HRESULT STDMETHODCALLTYPE sink_query(IDispatch *this, REFIID iid, void **out) {
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &IID_IDispatch)) return *out = NULL, E_NOINTERFACE;
    *out = this;
    ((Sink *)this)->references++;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE sink_add(IDispatch *this) { return (ULONG)++((Sink *)this)->references; }
static ULONG STDMETHODCALLTYPE sink_release(IDispatch *this) { return (ULONG)--((Sink *)this)->references; }
static HRESULT STDMETHODCALLTYPE sink_count(IDispatch *this, UINT *n) { return (void)this, *n = 0, S_OK; }
static HRESULT STDMETHODCALLTYPE sink_type(IDispatch *this, UINT i, LCID l, ITypeInfo **t) {
    return (void)this, (void)i, (void)l, *t = NULL, E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE sink_names(IDispatch *this, REFIID r, LPOLESTR *n, UINT c, LCID l, DISPID *d) {
    return (void)this, (void)r, (void)n, (void)c, (void)l, (void)d, E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE sink_invoke(IDispatch *this, DISPID id, REFIID r, LCID l, WORD f, DISPPARAMS *p,
                                             VARIANT *v, EXCEPINFO *e, UINT *a) {
    (void)r, (void)l, (void)f, (void)v, (void)e, (void)a;
    Sink *sink = (Sink *)this;
    sink->heard++;
    /* SheetChange(Sh, Target): the handler may call back into the application. */
    /* As Excel does, it names the arguments by number, so they are in the order of the declaration. */
    if (id == 0x61c && p->cArgs == 2 && p->cNamedArgs == 2 && p->rgvarg[1].vt == VT_DISPATCH) {
        VARIANT row;
        IDispatch *target = p->rgvarg[1].pdispVal;
        if (SUCCEEDED(invoke(target, L"Row", GET, &row, 0)) && row.lVal == 4) sink->changes++;
    }
    return S_OK;
}
static IDispatchVtbl sink_table = {sink_query, sink_add,   sink_release, sink_count,
                                   sink_type,  sink_names, sink_invoke};

static int has_key(const wchar_t *key) {
    HKEY open;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, key, 0, KEY_READ, &open)) return 0;
    RegCloseKey(open);
    return 1;
}

/* Wine 9 does not look for classes in the current user's part of the registry, as Windows does. There, and only
   there, the keys are copied to where it looks. */
static void for_wine(int there) {
    static const wchar_t *const keys[] = {L"DnaCalc.Application", L"DnaCalc.Application.1",
                                          L"CLSID\\{B363DB86-B412-4C60-91F2-9D538F75BB65}",
                                          L"TypeLib\\{7C1E5A42-3D9B-4F60-A6B1-5E2D8C4F9A17}"};
    if (!GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "wine_get_version")) return;
    for (int i = 0; i < 4; i++) {
        wchar_t key[128];
        HKEY to;
        swprintf(key, 128, L"Software\\Classes\\%ls", keys[i]);
        if (!there) {
            RegDeleteTreeW(HKEY_LOCAL_MACHINE, key);
        } else if (!RegCreateKeyExW(HKEY_LOCAL_MACHINE, key, 0, NULL, 0, KEY_ALL_ACCESS, NULL, &to, NULL)) {
            RegCopyTreeW(HKEY_CURRENT_USER, key, to);
            RegCloseKey(to);
        }
    }
}

static void registration(void) {
    CLSID clsid;
    check(SUCCEEDED(CLSIDFromProgID(L"DnaCalc.Application", &clsid)), "DnaCalc.Application is registered");
    check(!has_key(L"Software\\Classes\\Excel.Application"), "Excel.Application is not");
    check(!has_key(L"Software\\Classes\\CLSID\\{00024500-0000-0000-C000-000000000046}"), "nor Excel's class");
}

static void no_other_class(HMODULE library) {
    static const CLSID excel = {0x24500, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    typedef HRESULT(STDAPICALLTYPE * Get)(REFCLSID, REFIID, void **);
    Get get = (Get)(void (*)(void))GetProcAddress(library, "DllGetClassObject");
    void *factory = NULL;
    check(get && get(&excel, &IID_IClassFactory, &factory) == CLASS_E_CLASSNOTAVAILABLE && !factory,
          "the library does not answer for Excel's class");
}

static void workbook(IDispatch *app, const wchar_t *folder) {
    IDispatch *books = object(app, L"Workbooks");
    VARIANT v;
    check(books && count(books) == 0, "it starts with no workbook");
    check(SUCCEEDED(invoke(app, L"ActiveSheet", GET, &v, 0)) && (v.vt == VT_EMPTY || !v.pdispVal), "and no sheet");
    IDispatch *book = object(books, L"Add");
    IDispatch *sheet = book ? object(book, L"ActiveSheet") : NULL;
    if (!sheet) {
        check(0, "a workbook is added");
        return;
    }
    put(sheet, L"B1", number(250000));
    put(sheet, L"B2", number(0.095));
    put(sheet, L"B3", number(240));
    put(sheet, L"B4", text(L"=-PMT(B2/12,B3,B1)"));
    printf("     payment %.10f\n", value(sheet, L"B4"));
    check(value(sheet, L"B4") > 2330.32 && value(sheet, L"B4") < 2330.33, "a loan is calculated");

    IDispatch *cells = range(sheet, L"B1:B4");
    check(SUCCEEDED(invoke(cells, L"Value2", GET, &v, 0)) && v.vt == (VT_ARRAY | VT_VARIANT), "cells give an array");
    if (v.vt & VT_ARRAY) {
        VARIANT one;
        LONG at[2] = {3, 1};
        VariantInit(&one);
        SafeArrayGetElement(v.parray, at, &one);
        check(SafeArrayGetDim(v.parray) == 2 && one.vt == VT_R8 && one.dblVal == 240, "with rows and columns from 1");
        /* The same array goes back into cells. */
        IDispatch *to = range(sheet, L"D1:D4");
        check(SUCCEEDED(invoke(to, L"Value2", DISPATCH_PROPERTYPUT, NULL, 1, v)) && value(sheet, L"D3") == 240,
              "an array is entered");
        IDispatch_Release(to);
    }
    IDispatch_Release(cells);

    check(FAILED(invoke(sheet, L"Range", GET, &v, 1, text(L"no such name"))), "a name that is not there is an error");
    check(FAILED(invoke(books, L"Open", GET, &v, 1, text(L"C:\\no such file.xlsx"))) && last.bstrDescription &&
              !wcscmp(last.bstrSource, L"DNA Calc"),
          "an error has a description, and says it is DNA Calc's");
    HRESULT shown = invoke(app, L"Visible", DISPATCH_PROPERTYPUT, NULL, 1, truth(1));
    check(FAILED(shown) && last.bstrDescription, "it cannot be made visible, and says so");
    if (last.bstrDescription) printf("     %ls\n", last.bstrDescription);

    wchar_t path[MAX_PATH];
    swprintf(path, MAX_PATH, L"%ls\\com-client.xlsx", folder);
    DeleteFileW(path);
    check(SUCCEEDED(invoke(book, L"SaveAs", GET, NULL, 1, text(path))), "it is saved");
    IDispatch_Release(sheet);
    check(SUCCEEDED(invoke(book, L"Close", GET, NULL, 1, truth(0))) && count(books) == 0, "and closed");
    check(FAILED(invoke(book, L"Name", GET, &v, 0)), "a closed workbook answers nothing");
    IDispatch_Release(book);
    check(SUCCEEDED(invoke(books, L"Open", GET, &v, 1, text(path))) && v.vt == VT_DISPATCH, "it is opened again");
    if (v.vt == VT_DISPATCH) {
        sheet = object(v.pdispVal, L"ActiveSheet");
        check(value(sheet, L"B4") > 2330.32 && value(sheet, L"B4") < 2330.33, "with the same payment");
        IDispatch_Release(sheet);
        IDispatch_Release(v.pdispVal);
    }
    IDispatch_Release(books);
    DeleteFileW(path);
}

static long chosen(IDispatch *app) {
    VARIANT v;
    return SUCCEEDED(invoke(app, L"DnaCalcProcessor", GET, &v, 0)) && v.vt == VT_I4 ? v.lVal : -1;
}

/* DnaCalcProcessor is a property of ours that the type library does not have. LN of this number has another last bit
   on AMD's processors than on Intel's. */
static void processor(IDispatch *app) {
    union { unsigned long long bits; double value; } x = {0x420be30a078fed72ull}, got;
    long by_default = chosen(app);
    check(by_default >= 1 && by_default <= 3, "the application says which processor it calculates as");
    IDispatch *books = object(app, L"Workbooks"), *book = object(books, L"Add"), *sheet = object(book, L"ActiveSheet");
    put(sheet, L"A1", number(x.value));
    put(sheet, L"B1", text(L"=LN(A1)"));
    check(SUCCEEDED(invoke(app, L"DnaCalcProcessor", DISPATCH_PROPERTYPUT, NULL, 1, number(2))), "Intel is chosen");
    got.value = value(sheet, L"B1");
    check(chosen(app) == 2 && got.bits == 0x40376deebfb7f46dull, "and the open workbook is calculated again");
    check(SUCCEEDED(invoke(app, L"dnacalcprocessor", DISPATCH_PROPERTYPUT, NULL, 1, number(3))), "AMD is chosen");
    got.value = value(sheet, L"B1");
    check(chosen(app) == 3 && got.bits == 0x40376deebfb7f46eull, "and calculated again");
    check(FAILED(invoke(app, L"DnaCalcProcessor", DISPATCH_PROPERTYPUT, NULL, 1, number(9))) && last.bstrDescription,
          "a number it does not know is an error");
    check(FAILED(invoke(sheet, L"DnaCalcProcessor", GET, NULL, 0)), "a sheet has no such property");
    check(SUCCEEDED(invoke(app, L"DnaCalcProcessor", DISPATCH_PROPERTYPUT, NULL, 1, number(0))) &&
              chosen(app) == by_default,
          "0 is the default again");
    IDispatch_Release(sheet);
    invoke(book, L"Close", GET, NULL, 1, truth(0));
    IDispatch_Release(book);
    IDispatch_Release(books);
}

static void type_library(IDispatch *app) {
    static const GUID library = {0x7c1e5a42, 0x3d9b, 0x4f60, {0xa6, 0xb1, 0x5e, 0x2d, 0x8c, 0x4f, 0x9a, 0x17}};
    ITypeLib *types = NULL;
    HRESULT loaded = LoadRegTypeLib(&library, 1, 0, LOCALE_USER_DEFAULT, &types);
    check(SUCCEEDED(loaded), "the type library is registered");
    if (FAILED(loaded)) return;
    /* What an early-bound client does: the class's default interface from the library, then its members by number. */
    ITypeInfo *found = NULL, *face = NULL;
    MEMBERID member;
    USHORT many = 1;
    HREFTYPE reference;
    TYPEATTR *about = NULL;
    void *typed = NULL;
    wchar_t class_name[] = L"DnaCalcApplication"; /* FindName writes the name back as the library spells it */
    ITypeLib_FindName(types, class_name, 0, &found, &member, &many);
    check(many == 1 && found, "it has the class");
    if (found && SUCCEEDED(ITypeInfo_GetRefTypeOfImplType(found, 0, &reference)) &&
        SUCCEEDED(ITypeInfo_GetRefTypeInfo(found, reference, &face)) && SUCCEEDED(ITypeInfo_GetTypeAttr(face, &about))) {
        check(SUCCEEDED(IDispatch_QueryInterface(app, &about->guid, &typed)), "the object has the class's interface");
        LPOLESTR name = (LPOLESTR)L"Version";
        DISPID id;
        VARIANT v;
        DISPPARAMS none = {0};
        VariantInit(&v);
        check(typed && SUCCEEDED(ITypeInfo_GetIDsOfNames(face, &name, 1, &id)) &&
                  SUCCEEDED(IDispatch_Invoke((IDispatch *)typed, id, &IID_NULL, 0, DISPATCH_PROPERTYGET, &none, &v,
                                             NULL, NULL)) &&
                  v.vt == VT_BSTR && !wcscmp(v.bstrVal, L"16.0"),
              "and its members by number");
        VariantClear(&v);
        ITypeInfo_ReleaseTypeAttr(face, about);
    }
    if (typed) IDispatch_Release((IDispatch *)typed);
    if (face) ITypeInfo_Release(face);
    if (found) ITypeInfo_Release(found);
    ITypeLib_Release(types);
}

/* A client compiled against Excel's own interfaces calls members by their place in the table. */
static void tables(IDispatch *app) {
    static const IID application = {0x208D5, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    enum { RANGE = 40 };
    IDispatch *typed = NULL, *books, *book = NULL, *cells = NULL;
    check(SUCCEEDED(IDispatch_QueryInterface(app, &application, (void **)&typed)), "it has Excel's _Application interface");
    if (!typed) return;
    books = object(app, L"Workbooks");
    book = object(books, L"Add");
    typedef HRESULT(STDMETHODCALLTYPE * GetRange)(IDispatch *, VARIANT, VARIANT, IDispatch **);
    void **table = *(void ***)typed;
    VARIANT missing, address = text(L"B2:C3");
    VariantInit(&missing);
    missing.vt = VT_ERROR;
    missing.scode = DISP_E_PARAMNOTFOUND;
    HRESULT status = ((GetRange)table[RANGE])(typed, address, missing, &cells);
    VariantClear(&address);
    check(SUCCEEDED(status) && cells, "Range through the table, with VARIANTs by value");
    check(cells && SUCCEEDED(invoke(cells, L"Count", GET, &missing, 0)) && missing.lVal == 4, "and it is the right range");
    if (cells) IDispatch_Release(cells);
    if (book) IDispatch_Release(book);
    IDispatch_Release(books);
    IDispatch_Release(typed);
}

static void events(IDispatch *app) {
    Sink sink = {{&sink_table}, 1, 0, 0};
    IConnectionPointContainer *container = NULL;
    IConnectionPoint *point = NULL;
    DWORD cookie = 0;
    IDispatch_QueryInterface(app, &IID_IConnectionPointContainer, (void **)&container);
    if (container) IConnectionPointContainer_FindConnectionPoint(container, &IID_IDispatch, &point);
    check(point && SUCCEEDED(IConnectionPoint_Advise(point, (IUnknown *)&sink.face, &cookie)), "events are asked for");
    if (!point) return;
    IDispatch *books = object(app, L"Workbooks"), *book = object(books, L"Add"), *sheet = object(book, L"ActiveSheet");
    put(sheet, L"B4", number(1));
    check(sink.heard >= 2 && sink.changes == 1, "NewWorkbook and SheetChange arrive, and the handler may call back");
    IDispatch_Release(sheet);
    IDispatch_Release(book);
    IDispatch_Release(books);
    check(SUCCEEDED(IConnectionPoint_Unadvise(point, cookie)) && sink.references == 1, "and end");
    IConnectionPoint_Release(point);
    IConnectionPointContainer_Release(container);
}

static IDispatch *start(void) {
    CLSID clsid;
    IDispatch *app = NULL;
    HRESULT status = CLSIDFromProgID(L"DnaCalc.Application", &clsid);
    if (SUCCEEDED(status))
        status = CoCreateInstance(&clsid, NULL, CLSCTX_INPROC_SERVER, &IID_IDispatch, (void **)&app);
    if (FAILED(status)) printf("     0x%08lx\n", (unsigned long)status);
    return app;
}

int wmain(int argc, wchar_t **argv) {
    /* A fault ends the program without a window, and what was said before it is kept. */
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    setvbuf(stdout, NULL, _IONBF, 0);
    wchar_t folder[MAX_PATH];
    GetTempPathW(MAX_PATH, folder);
    size_t end = wcslen(folder);
    if (end && folder[end - 1] == L'\\') folder[end - 1] = 0;
    HMODULE library = LoadLibraryW(argc > 1 ? argv[1] : L"dnacalc.dll");
    if (!library) return printf("dnacalc.dll was not found\n"), 2;
    OleInitialize(NULL);
    check(entry(library, "DllRegisterServer") == S_OK, "the library registers itself");
    for_wine(1);
    registration();
    no_other_class(library);

    IDispatch *app = start(), *second = start();
    check(app && second && app != second, "each CreateObject starts an application of its own");
    if (app && second) {
        VARIANT v;
        check(SUCCEEDED(invoke(app, L"Name", GET, &v, 0)) && v.vt == VT_BSTR, "it has a name");
        if (v.vt == VT_BSTR) printf("     %ls\n", v.bstrVal);
        VariantClear(&v);
        workbook(app, folder);
        processor(app);
        type_library(app);
        tables(app);
        events(app);
        IDispatch *books = object(second, L"Workbooks");
        check(count(books) == 0, "the second application saw none of it");
        IDispatch_Release(books);
        check(SUCCEEDED(invoke(app, L"Quit", GET, NULL, 0)), "it quits");
        /* The last reference ends the application. Two hundred more start and end. */
        IDispatch_Release(app);
        IDispatch_Release(second);
        for (int i = 0; i < 200; i++) {
            IDispatch *one = start(), *held = one ? object(one, L"Workbooks") : NULL;
            if (!held) {
                check(0, "applications start and end");
                break;
            }
            IDispatch_Release(one);
            if (count(held) != 0) check(0, "an object keeps its application");
            IDispatch_Release(held);
        }
    }
    for_wine(0);
    check(entry(library, "DllUnregisterServer") == S_OK, "the registration is taken back");
    check(!has_key(L"Software\\Classes\\DnaCalc.Application"), "and leaves nothing");
    OleUninitialize();
    printf("%d failures\n", failures);
    return failures != 0;
}
