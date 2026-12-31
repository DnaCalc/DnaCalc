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

static void run(const dna_char *path, const dna_char *output) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, path, &book));
    check(dna_calculate(book, 1));
    dna_value a = dna_text(u"Funds!R1C1:R3C2"), b = dna_text(u"Funds!R5C1:R7C2");
    dna_value names[] = {output ? a : b, output ? b : a};
    dna_table ranges = {2, 1, names};
    dna_value args[] = {dna_array(&ranges), dna_number(-4157), dna_bool(1), dna_bool(1), dna_bool(0)};
    uint64_t dest = cells(u"Payment!A1");
    int32_t status = dna_member(book, dest, u"Consolidate", DNA_CALL, args, 5, NULL);
    if (output) {
        check(status);
        check(dna_calculate(book, 1));
        check(dna_workbook_save(book, output));
    } else {
        printf("Reversed status %d\n", status);
        assert(status != DNA_OK);
    }
    dna_release(book, dest);
    dna_engine_free(engine);
}

int main(void) {
    run(u"pending.xlsx", u"c-pending.xlsx");
    run(u"pending.xlsx", NULL);
    run(u"low.xlsx", u"c-low.xlsx");
    run(u"high.xlsx", u"c-high.xlsx");
    run(u"blank.xlsx", u"c-blank.xlsx");
    run(u"error.xlsx", u"c-error.xlsx");
}
