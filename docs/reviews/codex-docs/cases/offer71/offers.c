/* Run beside offers.xlsx. Delete the older of two loan offers. */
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

static void trial(int by_index, int refresh, const dna_char *path) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"offers.xlsx", &book));
    uint64_t sheet = get_object(0, u"ActiveSheet", NULL);
    dna_value approved = dna_text(u"Approved"), previous = dna_text(u"Previous");
    dna_value draft = dna_text(u"Draft"), index = dna_number(2);
    uint64_t old = get_object(sheet, u"Scenarios", by_index ? &index : &approved);
    uint64_t next = get_object(sheet, u"Scenarios", &draft);
    assert(old != next);
    check(dna_member(book, old, u"Name", DNA_PUT, &previous, 1, NULL));
    check(dna_member(book, next, u"Name", DNA_PUT, &approved, 1, NULL));
    if (refresh) {
        dna_release(book, old);
        old = get_object(sheet, u"Scenarios", &previous);
    }
    check(dna_member(book, old, u"Delete", DNA_CALL, NULL, 0, NULL));
    check(dna_workbook_save(book, path));
    dna_release(book, old);
    dna_release(book, next);
    dna_release(book, sheet);
    dna_engine_free(engine);

    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, path, &book));
    sheet = get_object(0, u"ActiveSheet", NULL);
    dna_value first = dna_number(1);
    uint64_t left = get_object(sheet, u"Scenarios", &first);
    check(dna_member(book, left, u"Show", DNA_CALL, NULL, 0, NULL));
    const dna_table *values;
    check(dna_get(book, u"B3:B4", &values));
    assert(values->cells[0].kind == DNA_NUMBER && values->cells[1].kind == DNA_NUMBER);
    printf("index %d refresh %d rate %.4f payment %.2f\n", by_index, refresh,
           values->cells[0].as.number, values->cells[1].as.number);
    dna_free(values);
    dna_release(book, left);
    dna_release(book, sheet);
    dna_engine_free(engine);
}

int main(void) {
    trial(0, 0, u"held-c.xlsx");
    trial(1, 0, u"index-c.xlsx");
    trial(0, 1, u"refresh-c.xlsx");
    return 0;
}
