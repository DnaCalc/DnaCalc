/* Show the stored finish time in hire.xlsx. */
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

static void bill(void) {
    const dna_table *values;
    check(dna_get(book, u"B3:B8", &values));
    for (int i = 0; i < 6; i++) {
        assert(values->cells[i].kind == DNA_NUMBER);
        printf("B%d %.17g\n", i + 3, values->cells[i].as.number);
    }
    dna_free(values);
}

int main(void) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"hire.xlsx", &book));
    uint64_t sheet = get_object(0, u"ActiveSheet", NULL);
    dna_value name = dna_text(u"Morning");
    uint64_t morning = get_object(sheet, u"Scenarios", &name);
    bill();
    check(dna_member(book, morning, u"Show", DNA_CALL, NULL, 0, NULL));
    check(dna_calculate(book, 1));
    bill();
    check(dna_workbook_save(book, u"c.xlsx"));
    dna_release(book, morning);
    dna_release(book, sheet);
    dna_engine_free(engine);
}
