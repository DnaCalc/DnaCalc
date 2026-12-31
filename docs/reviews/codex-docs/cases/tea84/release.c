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

static void mark_paid(uint64_t note) {
    dna_value msg = dna_text(u"PAID - send");
    check(dna_member(book, note, u"Text", DNA_CALL, &msg, 1, NULL));
}

enum method { KEPT, AGAIN, BEFORE, SORT_ONLY };

static void trial(enum method method, const dna_char *name) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"dispatch.xlsx", &book));
    uint64_t row = cells(u"A3");
    uint64_t tea = get_object(row, u"Comment", NULL);
    if (method == BEFORE) mark_paid(tea);
    uint64_t orders = cells(u"A2:C4"), units = cells(u"B2");
    dna_value args[] = { dna_empty(), dna_number(2) };
    args[0].kind = DNA_OBJECT;
    args[0].as.object = units;
    check(dna_member(book, orders, u"Sort", DNA_CALL, args, 2, NULL));
    if (method == AGAIN) {
        dna_release(book, tea);
        dna_release(book, row);
        row = cells(u"A2");
        tea = get_object(row, u"Comment", NULL);
    }
    if (method == KEPT || method == AGAIN) mark_paid(tea);
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, name));
    dna_release(book, tea);
    dna_release(book, row);
    dna_release(book, units);
    dna_release(book, orders);
    dna_engine_free(engine);
}

int main(void) {
    trial(KEPT, u"c-kept.xlsx");
    trial(AGAIN, u"c-again.xlsx");
    trial(BEFORE, u"c-before.xlsx");
    trial(SORT_ONLY, u"c-sort.xlsx");
    return 0;
}
