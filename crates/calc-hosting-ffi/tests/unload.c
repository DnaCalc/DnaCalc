/* A program that loads the library on a thread, uses it, lets it go, and ends the thread, as a macro's Declare does. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <dnacalc_functions.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

static void *work(void *name) {
    void *library = dlopen(name, RTLD_NOW);
    if (!library) {
        puts(dlerror());
        exit(1);
    }
    int (*make)(const dna_settings *, dna_engine **);
    void (*end)(dna_engine *);
    *(void **)&make = dlsym(library, "dna_engine_new");
    *(void **)&end = dlsym(library, "dna_engine_free");
    dna_engine *engine;
    if (make(NULL, &engine) != DNA_OK) exit(1);
    end(engine);
    dlclose(library);
    return NULL;
}

int main(int count, char **names) {
    for (int at = 1; at < count; at++) {
        pthread_t thread;
        if (pthread_create(&thread, NULL, work, names[at])) return 1;
        pthread_join(thread, NULL);
    }
    puts("ended");
    return 0;
}
