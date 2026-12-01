/* dc-vengg scratch: dlopen the xlOil UDF .so, bind a recording host callback, run xlAutoOpen; dump a backtrace on hang. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <execinfo.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include "xlcall.h"

static void on_alarm(int s) {
    void *frames[64];
    int n = backtrace(frames, 64);
    fprintf(stderr, "HANG: backtrace\n");
    backtrace_symbols_fd(frames, n, 2);
    _exit(3);
}
static int callback(int xlfn, int count, LPXLOPER12 *opers, LPXLOPER12 result) {
    fprintf(stderr, "host callback xlfn=%d count=%d\n", xlfn, count);
    if (xlfn == xlfRegister) { result->xltype = xltypeNum; result->val.num = 1.0; return xlretSuccess; }
    if (xlfn == xlGetName) {
        static XCHAR name[] = { 4, 'x', 'l', 'o', 'i' };
        result->xltype = xltypeStr; result->val.str = name; return xlretSuccess;
    }
    return xlretFailed;
}
int main(int argc, char **argv) {
    signal(SIGALRM, on_alarm);
    alarm(20);
    void *h = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!h) { fprintf(stderr, "dlopen: %s\n", dlerror()); return 1; }
    fprintf(stderr, "loaded\n");
    void (*bind)(DnaCalcMdCallBack12) = (void (*)(DnaCalcMdCallBack12))dlsym(h, "DnaCalcBindMdCallBack12");
    fprintf(stderr, "bind=%p\n", (void *)bind);
    if (bind) bind(callback);
    int (*open_)(void) = (int (*)(void))dlsym(h, "xlAutoOpen");
    fprintf(stderr, "xlAutoOpen=%p\n", (void *)open_);
    int r = open_();
    fprintf(stderr, "xlAutoOpen -> %d\n", r);
    {
        LPXLOPER12 (*add)(LPXLOPER12, LPXLOPER12) = (LPXLOPER12 (*)(LPXLOPER12, LPXLOPER12))dlsym(h, "XlOilAdd");
        XLOPER12 a = {0}, b = {0};
        a.xltype = xltypeNum; a.val.num = 2.0; b.xltype = xltypeNum; b.val.num = 3.0;
        LPXLOPER12 res = add(&a, &b);
        fprintf(stderr, "XlOilAdd -> type=0x%x num=%g err=%d\n", res->xltype, res->val.num, res->val.err);
    }
    return 0;
}
