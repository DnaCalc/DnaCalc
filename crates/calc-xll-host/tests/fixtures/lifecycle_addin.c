/*
 * dc-xiqbe.1: records the order of its lifecycle exports in the file named by DNA_LIFECYCLE_LOG,
 * and pins its own module in xlAutoOpen the way Excel-DNA's LockModule does; only xlAutoRemove
 * unpins it. xlAutoClose alone leaves the image mapped.
 */
#define _GNU_SOURCE
#include "xlcall.h"
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>

static void *pin;

static void note(const char *what) {
    const char *path = getenv("DNA_LIFECYCLE_LOG");
    FILE *file = path ? fopen(path, "a") : NULL;
    if (file) {
        fprintf(file, "%s\n", what);
        fclose(file);
    }
}

EXPORT int __stdcall xlAutoOpen(void) {
    Dl_info info;
    if (dladdr((void *)&xlAutoOpen, &info)) pin = dlopen(info.dli_fname, RTLD_NOW);
    note("xlAutoOpen");
    return 1;
}
EXPORT int __stdcall xlAutoRemove(void) {
    note("xlAutoRemove");
    if (pin) dlclose(pin);
    pin = NULL;
    return 1;
}
EXPORT int __stdcall xlAutoClose(void) {
    note("xlAutoClose");
    return 1;
}
