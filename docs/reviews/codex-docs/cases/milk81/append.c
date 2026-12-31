#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>

static void check(int status) {
    assert(status == DNA_OK);
}

static void append(const dna_char *input, int repeat, const dna_char *output) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *t;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, input, &book));
    if (repeat) {
        check(dna_workbook_formula(book, u"C3", &t));
        assert(t->cells[0].kind == DNA_TEXT);
        check(dna_enter(book, u"C3", t->cells[0].as.text));
        dna_free(t);
    }
    check(dna_enter(book, u"A5", u"Milk"));
    check(dna_enter(book, u"B5", u"4"));
    check(dna_get(book, u"F7:F8", &t));
    assert(t->cells[0].kind == DNA_NUMBER && t->cells[1].kind == DNA_NUMBER);
    printf("Repeat %d, bill %.0f on %.0f lines\n", repeat, t->cells[0].as.number, t->cells[1].as.number);
    dna_free(t);
    check(dna_workbook_save(book, output));
    dna_engine_free(engine);
}

int main(void) {
    append(u"orders.xlsx", 0, u"orders-c-direct.xlsx");
    append(u"orders.xlsx", 1, u"orders-c-repeat.xlsx");
    append(u"lookup.xlsx", 0, u"lookup-c-direct.xlsx");
    append(u"lookup.xlsx", 1, u"lookup-c-repeat.xlsx");
}
