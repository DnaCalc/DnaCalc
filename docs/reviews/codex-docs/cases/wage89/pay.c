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

static void run(const dna_char *output, const dna_char *address, const dna_char *field) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"shift.xlsx", &book));
    uint64_t target = cells(address);
    const dna_table *original;
    check(dna_member(book, target, field, DNA_GET, NULL, 0, &original));
    dna_value value = original->rows > 1 ? dna_array(original) : original->cells[0];
    check(dna_member(book, target, field, DNA_PUT, &value, 1, NULL));
    dna_free(original);
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, output));
    dna_release(book, target);
    dna_engine_free(engine);
}

int main(void) {
    run(u"c-block.xlsx", u"B2:B4", u"Formula2");
    run(u"c-finish.xlsx", u"B3", u"Formula2");
    run(u"c-times.xlsx", u"B2:B3", u"Value2");
    run(u"c-calc.xlsx", u"B4", u"Formula2");
}
