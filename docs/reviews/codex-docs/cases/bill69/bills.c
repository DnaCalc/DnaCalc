#include <stdio.h>
#include <stdlib.h>
#include <dnacalc.h>

#define check(call) do { if ((call) != DNA_OK) { fprintf(stderr, "Call failed at line %d\n", __LINE__); exit(1); } } while (0)

static void show(dna_workbook *book, const dna_char *ref) {
    const dna_table *answer;
    check(dna_get(book, ref, &answer));
    for (size_t i = 0; i < answer->rows * answer->columns; i++) {
        const dna_value *v = &answer->cells[i];
        if (v->kind != DNA_NUMBER) exit(2);
        printf(" %.0f (state %d)", v->as.number, (int)v->state);
    }
    dna_free(answer);
    puts("");
}

int main(void) {
    dna_engine *engine;
    dna_workbook *orders, *bill;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"Orders.xlsx", &orders));
    check(dna_calculate(orders, 1));
    check(dna_workbook_new(engine, &bill));
    check(dna_enter(bill, u"A1", u"Invoice"));
    check(dna_enter(bill, u"A2", u"Subtotal 109"));
    check(dna_enter(bill, u"A3", u"Subtotal 9"));
    check(dna_enter(bill, u"A4", u"Aggregate"));
    check(dna_enter(bill, u"A5", u"Source total"));
    check(dna_enter(bill, u"A6", u"Difference"));
    check(dna_enter(bill, u"B2", u"=SUBTOTAL(109,'[Orders.xlsx]Sheet1'!B2:B7)"));
    check(dna_enter(bill, u"B3", u"=SUBTOTAL(9,'[Orders.xlsx]Sheet1'!B2:B7)"));
    check(dna_enter(bill, u"B4", u"=AGGREGATE(9,1,'[Orders.xlsx]Sheet1'!B2:B7)"));
    check(dna_enter(bill, u"B5", u"='[Orders.xlsx]Sheet1'!B9"));
    check(dna_enter(bill, u"B6", u"=B2-B5"));
    check(dna_calculate(bill, 1));
    show(orders, u"Sheet1!B9");
    show(orders, u"Check!A1");
    show(bill, u"B2:B6");
    check(dna_workbook_save(bill, u"c.xlsx"));
    dna_engine_free(engine);
}
