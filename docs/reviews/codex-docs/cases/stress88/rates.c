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

static void run(const dna_char *output, double stop) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"loan.xlsx", &book));
    uint64_t target = cells(u"A9:A18");
    dna_value args[] = {dna_number(2), dna_number(-4132), dna_missing(),
                        dna_number(0.0025), dna_number(stop)};
    check(dna_member(book,target,u"DataSeries",DNA_CALL,args,stop ? 5 : 4,NULL));
    check(dna_calculate(book,1));
    check(dna_workbook_save(book,output));
    dna_release(book,target);
    dna_engine_free(engine);
}

int main(void) {
    run(u"c-stop.xlsx",0.115);
    run(u"c-length.xlsx",0);
    run(u"c-below.xlsx",0.1149);
    run(u"c-above.xlsx",0.1151);
}
