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

static void take(const dna_char *criterion, const dna_char *target) {
    check(dna_calculate(book, 1));
    uint64_t list = cells(u"A1:B4");
    dna_value test = dna_empty(), dest = dna_empty();
    test.kind = dest.kind = DNA_OBJECT;
    test.as.object = cells(criterion);
    dest.as.object = cells(target);
    dna_value args[] = {dna_number(2), test, dest, dna_bool(0)};
    check(dna_member(book, list, u"AdvancedFilter", DNA_CALL, args, 4, NULL));
    check(dna_calculate(book, 1));
    dna_release(book, dest.as.object);
    dna_release(book, test.as.object);
    dna_release(book, list);
}

static void run(const dna_char *input, const dna_char *output) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, input, &book));
    take(u"D1:D2", u"G1");
    check(dna_workbook_save(book, output));
    dna_engine_free(engine);
}

int main(void) {
    run(u"record.xlsx", u"c-record.xlsx");
    run(u"scale.xlsx", u"c-scale.xlsx");
    run(u"clean.xlsx", u"c-clean.xlsx");
}
