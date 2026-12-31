#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static dna_workbook *book;

static void check(int32_t status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc status %d\n", status);
        exit(1);
    }
}

static uint64_t get_object(uint64_t parent, const dna_char *name, const dna_value *key) {
    const dna_table *result;
    check(dna_member(book, parent, name, DNA_GET, key, key != NULL, &result));
    assert(result->cells[0].kind == DNA_OBJECT);
    uint64_t id = result->cells[0].as.object;
    dna_free(result);
    return id;
}

static uint64_t cells(const dna_char *address) {
    dna_value key = dna_text(address);
    return get_object(0, u"Range", &key);
}

static void run(const dna_char *path, const dna_char *output, int kind) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, path, &book));
    uint64_t source = cells(u"A2");
    dna_value target = dna_empty();
    target.kind = DNA_OBJECT;
    target.as.object = cells(u"A2:A5");
    if (kind < 0) {
        dna_value args[] = {dna_number(2), dna_number(3), dna_number(1), dna_number(1)};
        check(dna_member(book,target.as.object,u"DataSeries",DNA_CALL,args,4,NULL));
    } else {
        dna_value args[] = {target,dna_number(kind)};
        check(dna_member(book,source,u"AutoFill",DNA_CALL,args,2,NULL));
    }
    check(dna_calculate(book,1));
    check(dna_workbook_save(book,output));
    dna_release(book,target.as.object);
    dna_release(book,source);
    dna_engine_free(engine);
}

int main(void) {
    run(u"due.xlsx",u"c-due-days.xlsx",5);
    run(u"due.xlsx",u"c-due-auto.xlsx",0);
    run(u"due.xlsx",u"c-due-series.xlsx",2);
    run(u"due.xlsx",u"c-due-linear.xlsx",-1);
    run(u"time.xlsx",u"c-time-days.xlsx",5);
    run(u"time.xlsx",u"c-time-auto.xlsx",0);
    run(u"time.xlsx",u"c-time-series.xlsx",2);
    run(u"time.xlsx",u"c-time-linear.xlsx",-1);
}
