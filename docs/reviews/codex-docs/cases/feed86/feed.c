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

static void run(const dna_char *input, const dna_char *output) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, input, &book));
    check(dna_calculate(book, 1));
    uint64_t data = cells(u"Feed!A2:A4");
    dna_value start = dna_empty();
    start.kind = DNA_OBJECT;
    start.as.object = cells(u"Statement!A2");
    dna_value args[] = {start, dna_number(1), dna_number(1), dna_bool(0), dna_bool(0), dna_bool(0),
                        dna_bool(0), dna_bool(0), dna_bool(1), dna_text(u"|")};
    check(dna_member(book, data, u"TextToColumns", DNA_CALL, args, 10, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, output));
    dna_release(book, start.as.object);
    dna_release(book, data);
    dna_engine_free(engine);
}

int main(void) {
    run(u"pending.xlsx", u"c-update-pending.xlsx");
    run(u"blank.xlsx", u"c-update-blank.xlsx");
    run(u"error.xlsx", u"c-update-error.xlsx");
    run(u"known.xlsx", u"c-update-known.xlsx");
    return 0;
}
