/*
 * dc-flud4: an add-in with something still running when it is unloaded. DnaLiveTicks reads the add-in's own RTD
 * server through xlfRtd, and DnaLiveSlow answers from a thread after the milliseconds it is given. The file that
 * DNA_LIVE_LOG names gets a line at each step of its life.
 * Linux: cc -shared -fPIC -fshort-wchar -pthread -I<abi>/include live_addin.c <abi>/include/xlcall.c -ldl
 */
#define _GNU_SOURCE
#include "xlcall.h"
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void note(const char *what) {
    const char *path = getenv("DNA_LIVE_LOG");
    FILE *file = path ? fopen(path, "a") : NULL;
    if (file) {
        fprintf(file, "%s\n", what);
        fclose(file);
    }
}

static void text(XLOPER12 *oper, const wchar_t *chars) {
    size_t length = xlcall_wcslen(chars);
    XCHAR *buffer = (XCHAR *)malloc((length + 1) * sizeof(XCHAR));
    buffer[0] = (XCHAR)length;
    memcpy(buffer + 1, chars, length * sizeof(XCHAR));
    oper->xltype = xltypeStr;
    oper->val.str = buffer;
}

EXPORT LPXLOPER12 __stdcall DnaLiveTicks(void) {
    static XLOPER12 result;
    XLOPER12 parts[3];
    int index;
    text(&parts[0], L"DnaLive.Server");
    text(&parts[1], L"");
    text(&parts[2], L"ticks");
    if (Excel12(xlfRtd, &result, 3, &parts[0], &parts[1], &parts[2]) != xlretSuccess) {
        result.xltype = xltypeErr;
        result.val.err = xlerrNA;
    }
    for (index = 0; index < 3; index++) free(parts[index].val.str);
    return &result;
}

typedef struct Slow {
    XLOPER12 handle;
    double wait;
} Slow;

static void *slow(void *given) {
    Slow *call = (Slow *)given;
    XLOPER12 value;
    usleep((useconds_t)(call->wait * 1000.0));
    value.xltype = xltypeNum;
    value.val.num = call->wait;
    note("returned");
    Excel12(xlAsyncReturn, 0, 2, &call->handle, &value);
    free(call);
    return NULL;
}

EXPORT void __stdcall DnaLiveSlow(double wait, LPXLOPER12 handle) {
    pthread_t thread;
    Slow *call = (Slow *)malloc(sizeof(Slow));
    call->handle = *handle;
    call->wait = wait;
    note("called");
    pthread_create(&thread, NULL, slow, call);
    pthread_detach(thread);
}

/* The RTD server, as calc-xll-host's rtd.rs describes the exports. */
typedef struct Value {
    int32_t vt, reserved;
    double number;
    const XCHAR *text;
    int32_t length, reserved2;
} Value;
typedef int32_t (*Sink)(void *, int32_t, int32_t, const Value *);
static int32_t topic;

static int32_t tell(Sink sink, void *context, double number) {
    Value value;
    memset(&value, 0, sizeof value);
    value.vt = 5;
    value.number = number;
    return sink(context, 0, topic, &value);
}
EXPORT int64_t DnaCalcRtdCreate(const XCHAR *progid) { return progid[0] == 'D' || progid[0] == 'd'; }
EXPORT int32_t DnaCalcRtdServerStart(int64_t server, const void *events, int32_t *started) {
    (void)server;
    (void)events;
    note("server started");
    *started = 1;
    return 0;
}
EXPORT int32_t DnaCalcRtdConnectData(int64_t server, int32_t id, const XCHAR *const *strings, int32_t count, Sink sink,
                                     void *context) {
    (void)server;
    (void)strings;
    (void)count;
    topic = id;
    note("connected");
    return tell(sink, context, 7.0);
}
EXPORT int32_t DnaCalcRtdRefreshData(int64_t server, Sink sink, void *context, int32_t *count) {
    (void)server;
    *count = 1;
    return tell(sink, context, 8.0);
}
EXPORT int32_t DnaCalcRtdDisconnectData(int64_t server, int32_t id) {
    (void)server;
    (void)id;
    note("disconnected");
    return 0;
}
EXPORT int32_t DnaCalcRtdHeartbeat(int64_t server, int32_t *alive) {
    (void)server;
    *alive = 1;
    return 0;
}
EXPORT int32_t DnaCalcRtdServerTerminate(int64_t server) {
    (void)server;
    note("server ended");
    return 0;
}

static int register_function(LPXLOPER12 dll, const wchar_t *name, const wchar_t *types) {
    XLOPER12 parts[5], id;
    LPXLOPER12 arguments[6];
    int index, status;
    text(&parts[0], name);
    text(&parts[1], types);
    text(&parts[2], name);
    text(&parts[3], L"");
    parts[4].xltype = xltypeNum;
    parts[4].val.num = 1.0;
    arguments[0] = dll;
    for (index = 0; index < 5; index++) arguments[index + 1] = &parts[index];
    status = Excel12v(xlfRegister, &id, 6, arguments);
    for (index = 0; index < 4; index++) free(parts[index].val.str);
    return status == xlretSuccess;
}

EXPORT int __stdcall xlAutoOpen(void) {
    XLOPER12 dll;
    int ok;
    if (Excel12(xlGetName, &dll, 0) != xlretSuccess) return 0;
    ok = register_function(&dll, L"DnaLiveTicks", L"Q") && register_function(&dll, L"DnaLiveSlow", L">BX");
    Excel12(xlFree, 0, 1, &dll);
    note("open");
    return ok;
}
EXPORT int __stdcall xlAutoRemove(void) {
    note("remove");
    return 1;
}
EXPORT int __stdcall xlAutoClose(void) {
    note("close");
    return 1;
}
