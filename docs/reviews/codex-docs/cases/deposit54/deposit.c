#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void check(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc status %d\n", status);
        exit(1);
    }
}
static void payment(dna_workbook *book) {
    const dna_table *t;
    check(dna_get(book, u"B4", &t));
    if (t->cells[0].kind != DNA_NUMBER) exit(2);
    printf("B4 payment %.2f, state %d\n", t->cells[0].as.number, t->cells[0].state);
    dna_free(t);
}
static void steps(dna_workbook *book, const dna_char *cell) {
    const dna_table *t;
    check(dna_workbook_steps(book, cell, &t));
    for (const dna_value *s = t->cells; s < t->cells + 4*t->rows; s += 4) {
        if (s[3].kind != DNA_NUMBER) exit(3);
        printf("%.10g (state %d) ", s[3].as.number, s[3].state);
    }
    puts("");
    dna_free(t);
}
int main(void) {
    dna_engine *engine;
    dna_workbook *book;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"manual.xlsx", &book));
    dna_value deposit = dna_number(100000), rate = dna_number(0.115);
    check(dna_set(book, u"B6", &deposit, 1));
    check(dna_set(book, u"B3", &rate, 1));
    payment(book);
    steps(book, u"B1");
    steps(book, u"B4");
    check(dna_calculate(book, 0));
    payment(book);
    steps(book, u"B1");
    steps(book, u"B4");
    dna_engine_free(engine);
    return 0;
}
