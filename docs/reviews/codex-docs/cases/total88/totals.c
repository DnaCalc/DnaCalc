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
    uint64_t active = get_object(0, u"ActiveWorkbook", NULL);
    uint64_t sheets = get_object(active, u"Worksheets", NULL);
    dna_value source = dna_empty();
    source.kind = DNA_OBJECT;
    source.as.object = cells(u"North!C2:C3");
    dna_value args[] = {source, dna_number(2)};
    check(dna_member(book, sheets, u"FillAcrossSheets", DNA_CALL, args, 2, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, output));
    dna_release(book, source.as.object);
    dna_release(book, sheets);
    dna_release(book, active);
    dna_engine_free(engine);
}

int main(void) {
    run(u"tables.xlsx", u"c-tables.xlsx");
    run(u"plain.xlsx", u"c-plain.xlsx");
}
