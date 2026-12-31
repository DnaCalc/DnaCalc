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

int main(void) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"orders.xlsx", &book));
    uint64_t data = cells(u"A2:C4"), units = cells(u"B2");
    dna_value args[] = { dna_empty(), dna_number(2) };
    args[0].kind = DNA_OBJECT;
    args[0].as.object = units;
    check(dna_member(book, data, u"Sort", DNA_CALL, args, 2, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, u"c.xlsx"));
    dna_release(book, units);
    dna_release(book, data);
    dna_engine_free(engine);
    return 0;
}
