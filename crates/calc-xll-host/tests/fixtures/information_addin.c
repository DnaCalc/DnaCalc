/* Asks Excel's C API any function and gives back what it answered as text: the status, the kind of operand and
 * every value of an array. InfoM is registered as a macro-type function (#), InfoP as a plain one, InfoS as a
 * thread-safe one ($). InfoList is a command: it runs the questions of questions.tsv beside the add-in and
 * writes answers.tsv, inside one command. The same source builds as a Windows .xll and as a Linux .so. */
#include "xlcall.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
/* InfoM, InfoP and InfoS have equal bodies. Merged into one address, Excel gives all three the kind of the one registered
 * last, and InfoM gets status 2. */
#ifdef _MSC_VER
#pragma comment(linker, "/OPT:NOICF")
#endif
typedef int (__stdcall *Callback)(int, int, LPXLOPER12 *, LPXLOPER12);
int Excel12v(int fn, LPXLOPER12 result, int count, LPXLOPER12 opers[]) {
    static Callback callback;
    if (!callback) callback = (Callback)(void *)GetProcAddress(GetModuleHandleA(NULL), "MdCallBack12");
    return callback ? callback(fn, count, opers, result) : xlretFailed;
}
#endif

#define LIMIT 32000
typedef struct { XCHAR *at; int used; } Text;
static void put(Text *t, const char *s) { while (*s && t->used < LIMIT) t->at[1 + t->used++] = (XCHAR)(unsigned char)*s++; }
static void put_string(Text *t, const XCHAR *counted) {
    int i;
    put(t, "\"");
    for (i = 1; i <= (int)counted[0] && t->used < LIMIT; i++) {
        XCHAR c = counted[i];
        char code[8];
        if (c == '"' || c == '\\') { put(t, "\\"); t->at[1 + t->used++] = c; }
        else if (c < 32) { sprintf(code, "\\u%04x", c); put(t, code); }
        else t->at[1 + t->used++] = c;
    }
    put(t, "\"");
}
static void describe(Text *t, const XLOPER12 *v) {
    char n[96];
    static const struct { int code; const char *name; } errors[] = {{0, "#NULL!"}, {7, "#DIV/0!"}, {15, "#VALUE!"},
        {23, "#REF!"}, {29, "#NAME?"}, {36, "#NUM!"}, {42, "#N/A"}, {43, "#GETTING_DATA"}};
    unsigned i;
    int r, c;
    switch (v->xltype & 0x0fff) {
    case xltypeNum: sprintf(n, "%.17g", v->val.num); put(t, n); break;
    case xltypeInt: sprintf(n, "int %d", (int)v->val.w); put(t, n); break;
    case xltypeBool: put(t, v->val.xbool ? "TRUE" : "FALSE"); break;
    case xltypeStr: put_string(t, v->val.str); break;
    case xltypeErr:
        for (i = 0; i < sizeof errors / sizeof *errors; i++) if (errors[i].code == (int)v->val.err) { put(t, errors[i].name); return; }
        sprintf(n, "error %d", (int)v->val.err); put(t, n); break;
    case xltypeMissing: put(t, "missing"); break;
    case xltypeNil: put(t, "nil"); break;
    case xltypeMulti:
        sprintf(n, "array %dx%d {", (int)v->val.array.rows, (int)v->val.array.columns); put(t, n);
        for (r = 0; r < (int)v->val.array.rows && t->used < LIMIT; r++)
            for (c = 0; c < (int)v->val.array.columns && t->used < LIMIT; c++) {
                if (r || c) put(t, c ? "," : ";");
                describe(t, &v->val.array.lparray[r * v->val.array.columns + c]);
            }
        put(t, "}"); break;
    case xltypeSRef:
        sprintf(n, "sref R%dC%d:R%dC%d", (int)v->val.sref.ref.rwFirst + 1, (int)v->val.sref.ref.colFirst + 1, (int)v->val.sref.ref.rwLast + 1, (int)v->val.sref.ref.colLast + 1);
        put(t, n); break;
    case xltypeRef: {
        XLOPER12 name;
        LPXLOPER12 one = (LPXLOPER12)v;
        put(t, "ref ");
        if (Excel12v(xlSheetNm, &name, 1, &one) == xlretSuccess && (name.xltype & 0x0fff) == xltypeStr) {
            LPXLOPER12 held = &name;
            put_string(t, name.val.str);
            Excel12v(xlFree, 0, 1, &held);
        }
        for (i = 0; v->val.mref.lpmref && i < v->val.mref.lpmref->count; i++) {
            const XLREF12 *a = &v->val.mref.lpmref->reftbl[i];
            sprintf(n, " R%dC%d:R%dC%d", (int)a->rwFirst + 1, (int)a->colFirst + 1, (int)a->rwLast + 1, (int)a->colLast + 1);
            put(t, n);
        }
        break;
    }
    default: sprintf(n, "type 0x%x", (unsigned)v->xltype); put(t, n);
    }
}
static Text ask(int fn, int count, LPXLOPER12 *args) {
    Text t;
    XLOPER12 answer;
    LPXLOPER12 held = &answer;
    char status[32];
    int rc;
    memset(&answer, 0, sizeof answer);
    answer.xltype = xltypeNil;
    t.at = (XCHAR *)malloc((LIMIT + 200) * sizeof(XCHAR));
    t.used = 0;
    while (count && (args[count - 1]->xltype & 0x0fff) == xltypeMissing) count--;
    rc = Excel12v(fn, &answer, count, args);
    if (rc) { sprintf(status, "status %d ", rc); put(&t, status); }
    describe(&t, &answer);
    if (!rc) Excel12v(xlFree, 0, 1, &held);
    return t;
}
static LPXLOPER12 give(Text t) {
    LPXLOPER12 r = (LPXLOPER12)malloc(sizeof *r);
    t.at[0] = (XCHAR)t.used;
    r->xltype = xltypeStr | xlbitDLLFree;
    r->val.str = t.at;
    return r;
}
#define ASK(name) EXPORT LPXLOPER12 __stdcall name(int fn, LPXLOPER12 a, LPXLOPER12 b, LPXLOPER12 c, LPXLOPER12 d, LPXLOPER12 e) { \
    LPXLOPER12 args[5]; args[0] = a; args[1] = b; args[2] = c; args[3] = d; args[4] = e; return give(ask(fn, 5, args)); }
ASK(InfoM)
ASK(InfoP)
ASK(InfoS)
EXPORT void __stdcall xlAutoFree12(LPXLOPER12 r) { free(r->val.str); free(r); }

static void ascii(XLOPER12 *o, const char *s) {
    size_t n = strlen(s), i;
    o->xltype = xltypeStr;
    o->val.str = (XCHAR *)malloc((n + 1) * sizeof(XCHAR));
    o->val.str[0] = (XCHAR)n;
    for (i = 0; i < n; i++) o->val.str[i + 1] = (XCHAR)(unsigned char)s[i];
}
/* One operand of a question: a number, TRUE or FALSE, "text", R1C1 text with a sheet, or nothing. */
static void operand(XLOPER12 *o, const char *s, int *borrowed) {
    char *end;
    double n = strtod(s, &end);
    *borrowed = 0;
    if (!*s) { o->xltype = xltypeMissing; return; }
    if (!*end) { o->xltype = xltypeNum; o->val.num = n; return; }
    if (!strcmp(s, "TRUE") || !strcmp(s, "FALSE")) { o->xltype = xltypeBool; o->val.xbool = *s == 'T'; return; }
    if (*s == '"') {
        char copy[600];
        size_t length = strlen(s);
        if (length > 590) length = 590;
        memcpy(copy, s + 1, length - 1);
        copy[length - 2] = 0;
        ascii(o, copy);
        return;
    }
    {   /* TEXTREF gives the reference that the R1C1 text names. */
        XLOPER12 text;
        LPXLOPER12 one = &text;
        ascii(&text, s);
        if (Excel12v(xlfTextref, o, 1, &one) != xlretSuccess) o->xltype = xltypeMissing;
        else *borrowed = 1;
        free(text.val.str);
    }
}
/* The questions: `id <tab> function number <tab> operand <tab> operand ...`. The answers: `id <tab> answer`, in UTF-8. */
static void utf8(FILE *f, const Text *t) {
    int i;
    for (i = 1; i <= t->used; i++) {
        unsigned c = t->at[i];
        if (c >= 0xd800 && c < 0xdc00 && i < t->used) { c = 0x10000 + ((c - 0xd800) << 10) + (t->at[++i] - 0xdc00); }
        if (c < 0x80) fputc((int)c, f);
        else if (c < 0x800) { fputc(0xc0 | c >> 6, f); fputc(0x80 | (c & 63), f); }
        else if (c < 0x10000) { fputc(0xe0 | c >> 12, f); fputc(0x80 | (c >> 6 & 63), f); fputc(0x80 | (c & 63), f); }
        else { fputc(0xf0 | c >> 18, f); fputc(0x80 | (c >> 12 & 63), f); fputc(0x80 | (c >> 6 & 63), f); fputc(0x80 | (c & 63), f); }
    }
}
EXPORT int __stdcall InfoList(void) {
    char from[1200], to[1200], line[4000];
    FILE *in, *out;
    XLOPER12 own;
    LPXLOPER12 one = &own;
    int length = 0;
    /* questions.tsv and answers.tsv are beside the add-in. */
    if (Excel12v(xlGetName, &own, 0, 0) != xlretSuccess) return 0;
    if ((own.xltype & 0x0fff) == xltypeStr) {
        int i;
        for (i = 1; i <= (int)own.val.str[0] && i < 1100; i++) {
            from[i - 1] = (char)own.val.str[i];
            if (from[i - 1] == '/' || from[i - 1] == '\\') length = i;
        }
    }
    Excel12v(xlFree, 0, 1, &one);
    memcpy(to, from, (size_t)length);
    strcpy(from + length, "questions.tsv");
    strcpy(to + length, "answers.tsv");
    if (!(in = fopen(from, "r"))) return 0;
    if (!(out = fopen(to, "wb"))) { fclose(in); return 0; }
    while (fgets(line, sizeof line, in)) {
        char *parts[13] = {0}, *at = line;
        XLOPER12 values[10];
        LPXLOPER12 args[10];
        int borrowed[10], i, n = 0;
        Text t;
        line[strcspn(line, "\r\n")] = 0;
        if (!*line) continue;
        while (at && n < 12) { parts[n++] = at; at = strchr(at, '\t'); if (at) *at++ = 0; }
        for (i = 0; i < 10; i++) { operand(&values[i], i + 2 < n ? parts[i + 2] : "", &borrowed[i]); args[i] = &values[i]; }
        t = ask(atoi(parts[1]), 10, args);
        fprintf(out, "%s\t", parts[0]);
        utf8(out, &t);
        fputc('\n', out);
        fflush(out);
        free(t.at);
        for (i = 0; i < 10; i++) {
            if (borrowed[i]) Excel12v(xlFree, 0, 1, &args[i]);
            else if ((values[i].xltype & 0x0fff) == xltypeStr) free(values[i].val.str);
        }
    }
    fclose(in);
    fclose(out);
    return 1;
}

static void enter(LPXLOPER12 dll, const char *procedure, const char *types, double kind) {
    XLOPER12 p[5], id;
    LPXLOPER12 args[6];
    int i;
    ascii(&p[0], procedure); ascii(&p[1], types); ascii(&p[2], procedure); ascii(&p[3], "");
    p[4].xltype = xltypeNum; p[4].val.num = kind;
    args[0] = dll;
    for (i = 0; i < 5; i++) args[i + 1] = &p[i];
    Excel12v(xlfRegister, &id, 6, args);
    for (i = 0; i < 4; i++) free(p[i].val.str);
}
EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 dll;
    LPXLOPER12 one = &dll;
    if (Excel12v(xlGetName, &dll, 0, 0) != xlretSuccess) return 0;
    enter(&dll, "InfoM", "QJUUUUU#", 1);
    enter(&dll, "InfoP", "QJUUUUU", 1);
    enter(&dll, "InfoS", "QJQQQQQ$", 1);
    enter(&dll, "InfoList", "A", 2);
    Excel12v(xlFree, 0, 1, &one);
    return 1;
}
EXPORT int __stdcall xlAutoClose(void) { return 1; }
