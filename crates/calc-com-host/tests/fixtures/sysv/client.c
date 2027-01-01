/* A C client of the Linux binary COM projection: it only sees raw IUnknown/IDispatch pointers
   and the two BSTR helpers the host hands it. Stands in for a third-party C/C++ caller. */
#include <stdint.h>
#include <string.h>

typedef struct { uint32_t d1; uint16_t d2, d3; uint8_t d4[8]; } GUID;
typedef struct IDispatch IDispatch;
typedef struct {
    int32_t (*QueryInterface)(IDispatch*, const GUID*, void**);
    uint32_t (*AddRef)(IDispatch*);
    uint32_t (*Release)(IDispatch*);
    int32_t (*GetTypeInfoCount)(IDispatch*, uint32_t*);
    int32_t (*GetTypeInfo)(IDispatch*, uint32_t, uint32_t, void**);
    int32_t (*GetIDsOfNames)(IDispatch*, const GUID*, uint16_t**, uint32_t, uint32_t, int32_t*);
    int32_t (*Invoke)(IDispatch*, int32_t, const GUID*, uint32_t, uint16_t, void*, void*, void*, uint32_t*);
} IDispatchVtbl;
struct IDispatch { const IDispatchVtbl* v; };

typedef struct {
    uint16_t vt, r1, r2, r3;
    union { int32_t l; double dbl; uint16_t* bstr; IDispatch* disp; int16_t b; int16_t* pb; uint64_t raw[2]; } u;
} VARIANT;
typedef struct { VARIANT* rgvarg; int32_t* named; uint32_t cArgs, cNamed; } DISPPARAMS;

typedef struct {
    uint16_t* (*alloc_len)(const uint16_t*, uint32_t);
    void (*free_bstr)(uint16_t*);
    uint32_t (*bstr_len)(const uint16_t*);
    void (*safe_array_destroy)(void*);
} Helpers;

#define DISPATCH_METHOD 1
#define DISPATCH_PROPERTYGET 2

/* Calls Application.Version through IDispatch::Invoke. Returns the HRESULT; writes the
   version's UTF-16 units into out (capacity 16). */
int32_t client_get_version(IDispatch* app, const Helpers* h, uint16_t* out, uint32_t* len) {
    GUID none; memset(&none, 0, sizeof none);
    uint16_t name[] = { 'V','e','r','s','i','o','n', 0 };
    uint16_t* names[1] = { name };
    int32_t id = -1;
    int32_t hr = app->v->GetIDsOfNames(app, &none, names, 1, 0, &id);
    if (hr) return hr;
    DISPPARAMS p = { 0, 0, 0, 0 };
    VARIANT r; memset(&r, 0, sizeof r);
    hr = app->v->Invoke(app, id, &none, 0, DISPATCH_PROPERTYGET, &p, &r, 0, 0);
    if (hr) return hr;
    if (r.vt != 8) return -1;
    *len = h->bstr_len(r.u.bstr);
    for (uint32_t i = 0; i < *len && i < 16; i++) out[i] = r.u.bstr[i];
    h->free_bstr(r.u.bstr);
    return 0;
}

/* Application.Application returns a new Application wrapper; release it and the caller's own. */
int32_t client_get_parent_app(IDispatch* app, IDispatch** out) {
    GUID none; memset(&none, 0, sizeof none);
    uint16_t name[] = { 'A','p','p','l','i','c','a','t','i','o','n', 0 };
    uint16_t* names[1] = { name };
    int32_t id = -1;
    int32_t hr = app->v->GetIDsOfNames(app, &none, names, 1, 0, &id);
    if (hr) return hr;
    DISPPARAMS p = { 0, 0, 0, 0 };
    VARIANT r; memset(&r, 0, sizeof r);
    hr = app->v->Invoke(app, id, &none, 0, DISPATCH_PROPERTYGET, &p, &r, 0, 0);
    if (hr) return hr;
    if (r.vt != 9) return -1;
    *out = r.u.disp;
    return 0;
}

/* Application.Range("A1") on the values-only profile: a typed Excel error, via EXCEPINFO. */
int32_t client_range_hr(IDispatch* app, const Helpers* h, int32_t* scode) {
    GUID none; memset(&none, 0, sizeof none);
    uint16_t name[] = { 'R','a','n','g','e', 0 };
    uint16_t* names[1] = { name };
    int32_t id = -1;
    int32_t hr = app->v->GetIDsOfNames(app, &none, names, 1, 0, &id);
    if (hr) return hr;
    uint16_t a1[] = { 'A', '1' };
    VARIANT arg; memset(&arg, 0, sizeof arg);
    arg.vt = 8; arg.u.bstr = h->alloc_len(a1, 2);
    DISPPARAMS p = { &arg, 0, 1, 0 };
    VARIANT r; memset(&r, 0, sizeof r);
    struct { uint16_t code, res; uint16_t* src; uint16_t* desc; uint16_t* help; uint32_t ctx; void* rsv; void* fill; int32_t scode; } ex;
    memset(&ex, 0, sizeof ex);
    hr = app->v->Invoke(app, id, &none, 0, DISPATCH_PROPERTYGET | DISPATCH_METHOD, &p, &r, &ex, 0);
    h->free_bstr(arg.u.bstr);
    *scode = ex.scode;
    if (ex.src) h->free_bstr(ex.src);
    if (ex.desc) h->free_bstr(ex.desc);
    return hr;
}

/* ---- early-bound calls through the interface's own vtable ---- */
static void* slot_fn(void* iface, int slot) { return (*(void***)iface)[slot]; }

int32_t client_query(IDispatch* obj, const GUID* iid, void** out) {
    return obj->v->QueryInterface(obj, iid, out);
}

/* _Application::get_Version(BSTR* retval) */
int32_t client_early_version(void* iface, int slot, const Helpers* h, uint16_t* out, uint32_t* len) {
    int32_t (*fn)(void*, int32_t, uint16_t**) = slot_fn(iface, slot); /* [lcid] then retval */
    uint16_t* bstr = 0;
    int32_t hr = fn(iface, 0, &bstr);
    if (hr) return hr;
    *len = h->bstr_len(bstr);
    for (uint32_t i = 0; i < *len && i < 16; i++) out[i] = bstr[i];
    h->free_bstr(bstr);
    return 0;
}

/* _Application::Run(Macro, Arg1..Arg30, VARIANT* retval): 31 by-value VARIANTs, passed on the stack. */
#define M5 m, m, m, m, m
int32_t client_early_run(void* iface, int slot, const Helpers* h, double* result) {
    int32_t (*fn)(void*, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT,
                  VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT,
                  VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT, VARIANT,
                  VARIANT, VARIANT*) = slot_fn(iface, slot);
    VARIANT m; memset(&m, 0, sizeof m); m.vt = 10; m.u.l = (int32_t)0x80020004u; /* VT_ERROR, DISP_E_PARAMNOTFOUND */
    VARIANT name; memset(&name, 0, sizeof name);
    uint16_t text[] = { 'M', 'a', 'c', 'r', 'o' };
    name.vt = 8; name.u.bstr = h->alloc_len(text, 5);
    VARIANT r; memset(&r, 0, sizeof r);
    VARIANT last; memset(&last, 0, sizeof last); last.vt = 3; last.u.l = 7; /* Arg30 = 7 */
    int32_t hr = fn(iface, name, M5, M5, M5, M5, M5, m, m, m, m, last, &r);
    h->free_bstr(name.u.bstr);
    if (hr) return hr;
    if (r.vt != 5) return -1;
    *result = r.u.dbl;
    return 0;
}

/* ---- an event sink: a C object implementing IDispatch ---- */
#include <stdlib.h>
typedef struct {
    const IDispatchVtbl* v;
    int32_t refs, calls;
    int32_t last_dispid;
    uint32_t cargs, cnamed;
    uint16_t vt0;
    int32_t named0;
    int32_t cancel_on_call; /* 1: set the trailing ByRef Boolean to TRUE. 2: handle no event (DISP_E_MEMBERNOTFOUND) */
} Sink;
static int32_t sink_qi(IDispatch* s, const GUID* iid, void** out) { *out = s; ((Sink*)s)->refs++; return 0; }
static uint32_t sink_addref(IDispatch* s) { return (uint32_t)++((Sink*)s)->refs; }
static uint32_t sink_release(IDispatch* s) { return (uint32_t)--((Sink*)s)->refs; }
static int32_t sink_count(IDispatch* s, uint32_t* n) { *n = 0; return 0; }
static int32_t sink_info(IDispatch* s, uint32_t i, uint32_t l, void** o) { return -2147467263; }
static int32_t sink_ids(IDispatch* s, const GUID* g, uint16_t** n, uint32_t c, uint32_t l, int32_t* ids) { return -2147352570; }
static int32_t sink_invoke(IDispatch* s, int32_t id, const GUID* g, uint32_t l, uint16_t f, void* params, void* res, void* ex, uint32_t* e) {
    Sink* k = (Sink*)s;
    DISPPARAMS* p = (DISPPARAMS*)params;
    k->calls++; k->last_dispid = id; k->cargs = p->cArgs; k->cnamed = p->cNamed;
    k->vt0 = p->cArgs ? p->rgvarg[0].vt : 0xFFFF;
    k->named0 = p->cNamed ? p->named[0] : -1;
    if (k->cancel_on_call == 2) return -2147352573;
    if (k->cancel_on_call == 1 && p->cArgs && (p->rgvarg[p->cArgs - 1].vt == (0x4000 | 11)))
        *p->rgvarg[p->cArgs - 1].u.pb = -1;
    return 0;
}
static const IDispatchVtbl sink_vtbl = { sink_qi, sink_addref, sink_release, sink_count, sink_info, sink_ids, sink_invoke };
void* sink_new(int cancel) {
    Sink* k = calloc(1, sizeof *k);
    k->v = &sink_vtbl; k->refs = 1; k->cancel_on_call = cancel;
    return k;
}
int32_t sink_refs(void* s) { return ((Sink*)s)->refs; }
int32_t sink_calls(void* s) { return ((Sink*)s)->calls; }
int32_t sink_last_dispid(void* s) { return ((Sink*)s)->last_dispid; }
uint32_t sink_cargs(void* s) { return ((Sink*)s)->cargs; }
uint32_t sink_cnamed(void* s) { return ((Sink*)s)->cnamed; }
uint32_t sink_vt0(void* s) { return ((Sink*)s)->vt0; }
int32_t sink_named0(void* s) { return ((Sink*)s)->named0; }
void sink_free(void* s) { free(s); }

/* IConnectionPointContainer::FindConnectionPoint is slot 4; IConnectionPoint::Advise slot 5,
   Unadvise slot 6; all through the raw vtables. */
int32_t client_find_point(void* container, const GUID* iid, void** point) {
    int32_t (*fn)(void*, const GUID*, void**) = slot_fn(container, 4);
    return fn(container, iid, point);
}
int32_t client_advise(void* point, void* sink, uint32_t* cookie) {
    int32_t (*fn)(void*, void*, uint32_t*) = slot_fn(point, 5);
    return fn(point, sink, cookie);
}
int32_t client_unadvise(void* point, uint32_t cookie) {
    int32_t (*fn)(void*, uint32_t) = slot_fn(point, 6);
    return fn(point, cookie);
}
uint32_t client_release(void* obj) {
    uint32_t (*fn)(void*) = slot_fn(obj, 2);
    return fn(obj);
}

/* Late-bound call by name: args are in IDispatch order (last argument first). For a property put
   pass put=1: the value is args[0] and DISPID_PROPERTYPUT names it. out may be null. Returns the
   HRESULT; *scode receives the EXCEPINFO scode when the call raised an exception. */
int32_t client_invoke(IDispatch* obj, const char* name8, int put, VARIANT* args, uint32_t n, VARIANT* out, const Helpers* h, int32_t* scode) {
    GUID none; memset(&none, 0, sizeof none);
    uint16_t name[64]; uint32_t i = 0;
    for (; name8[i] && i < 63; i++) name[i] = (uint16_t)name8[i];
    name[i] = 0;
    uint16_t* names[1] = { name };
    int32_t id = -1;
    int32_t hr = obj->v->GetIDsOfNames(obj, &none, names, 1, 0, &id);
    if (hr) return hr;
    int32_t putid = -3;
    DISPPARAMS p = { args, put ? &putid : 0, n, put ? 1u : 0u };
    uint16_t flags = put ? 4 : (n ? (DISPATCH_PROPERTYGET | DISPATCH_METHOD) : DISPATCH_PROPERTYGET);
    struct { uint16_t code, res; uint16_t* src; uint16_t* desc; uint16_t* help; uint32_t ctx; void* rsv; void* fill; int32_t scode; } ex;
    memset(&ex, 0, sizeof ex);
    hr = obj->v->Invoke(obj, id, &none, 0, flags, &p, out, &ex, 0);
    *scode = ex.scode;
    if (ex.src) h->free_bstr(ex.src);
    if (ex.desc) h->free_bstr(ex.desc);
    return hr;
}

/* _Application::get_Range(Cell1, Cell2, Range** retval): two by-value VARIANTs. */
int32_t client_early_range(void* iface, int slot, const Helpers* h, const uint16_t* address, uint32_t len, void** range) {
    int32_t (*fn)(void*, VARIANT, VARIANT, void**) = slot_fn(iface, slot);
    VARIANT a; memset(&a, 0, sizeof a); a.vt = 8; a.u.bstr = h->alloc_len(address, len);
    VARIANT missing; memset(&missing, 0, sizeof missing); missing.vt = 10; missing.u.l = (int32_t)0x80020004u;
    int32_t hr = fn(iface, a, missing, range);
    h->free_bstr(a.u.bstr);
    return hr;
}

/* What `For Each` does: ask the object that _NewEnum gave for its IEnumVARIANT, and take items, `step` at a time, until
   there are no more. Then a clone of the enumerator at its start has to give the same first item's type. */
typedef struct IEnumVARIANT IEnumVARIANT;
typedef struct {
    int32_t (*QueryInterface)(IEnumVARIANT*, const GUID*, void**);
    uint32_t (*AddRef)(IEnumVARIANT*);
    uint32_t (*Release)(IEnumVARIANT*);
    int32_t (*Next)(IEnumVARIANT*, uint32_t, VARIANT*, uint32_t*);
    int32_t (*Skip)(IEnumVARIANT*, uint32_t);
    int32_t (*Reset)(IEnumVARIANT*);
    int32_t (*Clone)(IEnumVARIANT*, IEnumVARIANT**);
} IEnumVARIANTVtbl;
struct IEnumVARIANT { const IEnumVARIANTVtbl* v; };
int32_t client_each(IDispatch* unknown, uint32_t step, VARIANT* out, uint32_t* count) {
    static const GUID iid = { 0x20404, 0, 0, { 0xC0, 0, 0, 0, 0, 0, 0, 0x46 } };
    IEnumVARIANT *items, *clone;
    int32_t hr = unknown->v->QueryInterface(unknown, &iid, (void**)&items);
    if (hr) return hr;
    *count = 0;
    uint32_t given;
    do {
        hr = items->v->Next(items, step, out + *count, &given);
        *count += given;
    } while (!hr);
    if (hr != 1) return hr;
    if (items->v->Reset(items) || items->v->Clone(items, &clone)) return -1;
    items->v->Release(items);
    VARIANT first;
    hr = clone->v->Next(clone, 1, &first, 0);
    if (!hr && first.vt != out[0].vt) hr = -1;
    if (!hr) first.u.disp->v->Release(first.u.disp);
    if (!hr && clone->v->Skip(clone, *count - 1)) hr = -1;
    if (!hr && clone->v->Next(clone, 1, &first, 0) != 1) hr = -1;
    clone->v->Release(clone);
    return hr;
}
