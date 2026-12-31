/* Test the input reference in a What-if Data Table after three layout changes. */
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

static uint64_t cells(const dna_char *addr) {
    dna_value name = dna_text(addr);
    return get_object(0, u"Range", &name);
}

static void trial(int kind, const dna_char *file) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"loads.xlsx", &book));
    if (kind == 1) {
        dna_value down = dna_number(-4121);
        check(dna_member(book, cells(u"A2:C2"), u"Insert", DNA_CALL, &down, 1, NULL));
    } else if (kind == 2) {
        dna_value dest = dna_empty();
        dest.kind = DNA_OBJECT;
        dest.as.object = cells(u"A7");
        check(dna_member(book, cells(u"A3:C3"), u"Cut", DNA_CALL, &dest, 1, NULL));
    } else {
        uint64_t row = get_object(cells(u"A2"), u"EntireRow", NULL);
        check(dna_member(book, row, u"Insert", DNA_CALL, NULL, 0, NULL));
    }
    check(dna_calculate(book, 1));
    const dna_table *result;
    check(dna_get(book, kind == 3 ? u"E4:E7" : u"E3:E6", &result));
    for (int i = 0; i < 4; ++i) {
        assert(result->cells[i].kind == DNA_NUMBER);
        printf("%.2f ", result->cells[i].as.number);
    }
    puts("");
    dna_free(result);
    check(dna_workbook_save(book, file));
    dna_engine_free(engine);
}

int main(void) {
    trial(1, u"c-insert.xlsx");
    trial(2, u"c-cut.xlsx");
    trial(3, u"c-row.xlsx");
}
