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

static void trial(int refresh, int use_range, const dna_char *name) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"bills.xlsx", &book));
    dna_value bills = dna_text(u"Bills");
    dna_value offer = dna_text(u"Offer");
    dna_value estimate = dna_text(u"Estimate");
    uint64_t sheet = get_object(0, u"ActiveSheet", NULL);
    uint64_t tables = get_object(sheet, u"ListObjects", NULL);
    uint64_t table = get_object(tables, u"Item", &bills);
    uint64_t columns = get_object(table, u"ListColumns", NULL);
    uint64_t draft = get_object(columns, u"Item", &offer);
    uint64_t old = get_object(columns, u"Item", &estimate);
    uint64_t cells = get_object(draft, u"DataBodyRange", NULL);
    check(dna_member(book, old, u"Delete", DNA_CALL, NULL, 0, NULL));
    if (refresh) {
        dna_release(book, draft);
        draft = get_object(columns, u"Item", &offer);
    }
    if (!use_range) {
        dna_release(book, cells);
        cells = get_object(draft, u"DataBodyRange", NULL);
    }
    check(dna_member(book, cells, u"ClearContents", DNA_CALL, NULL, 0, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, name));
    uint64_t objects[] = {cells, old, draft, columns, table, tables, sheet};
    for (int i = 0; i < 7; i++) dna_release(book, objects[i]);
    dna_engine_free(engine);
}

int main(void) {
    trial(0, 0, u"c-column.xlsx");
    trial(1, 0, u"c-again.xlsx");
    trial(0, 1, u"c-range.xlsx");
    return 0;
}
