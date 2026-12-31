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

static void trial(int refresh, int use_range, const dna_char *file) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"jobs.xlsx", &book));
    dna_value key = dna_text(u"HoursWorked");
    dna_value obsolete = dna_text(u"LastWeek");
    dna_value corner = dna_text(u"A1");
    uint64_t wb = get_object(0, u"ActiveWorkbook", NULL);
    uint64_t names = get_object(wb, u"Names", NULL);
    uint64_t hours = get_object(names, u"Item", &key);
    uint64_t cells = get_object(hours, u"RefersToRange", NULL);
    uint64_t old = get_object(names, u"Item", &obsolete);
    check(dna_member(book, old, u"Delete", DNA_CALL, NULL, 0, NULL));
    uint64_t top = get_object(0, u"Range", &corner);
    uint64_t row = get_object(top, u"EntireRow", NULL);
    check(dna_member(book, row, u"Insert", DNA_CALL, NULL, 0, NULL));
    dna_value title = dna_text(u"Friday");
    check(dna_set(book, u"A1", &title, 1));
    if (refresh) {
        dna_release(book, hours);
        hours = get_object(names, u"Item", &key);
    }
    if (!use_range) {
        dna_release(book, cells);
        cells = get_object(hours, u"RefersToRange", NULL);
    }
    dna_value length = dna_number(8);
    check(dna_member(book, cells, u"Value2", DNA_PUT, &length, 1, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, file));
    uint64_t objects[] = {row, top, old, cells, hours, names, wb};
    for (int i = 0; i < 7; i++) dna_release(book, objects[i]);
    dna_engine_free(engine);
}

int main(void) {
    trial(0, 0, u"c-held.xlsx");
    trial(1, 0, u"c-again.xlsx");
    trial(0, 1, u"c-range.xlsx");
    return 0;
}
