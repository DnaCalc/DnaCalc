#include <stdio.h>
#include <dnacalc.h>

int main(void) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *t;
    if (dna_engine_new(NULL, &engine) || dna_workbook_new(engine, &book)) return 1;
    dna_value prices[] = {dna_number(30), dna_number(10), dna_number(20)};
    if (dna_set(book, u"B1:B3", prices, 3) ||
        dna_enter(book, u"D1", u"=SORT(B1:B3)") ||
        dna_enter(book, u"E1", u"=SUM(D1#)")) return 1;
    if (dna_get(book, u"D1:E3", &t)) return 1;
    printf("D1:D3 = %g %g %g, E1 = %g\n", t->cells[0].as.number,
           t->cells[2].as.number, t->cells[4].as.number, t->cells[1].as.number);
    dna_free(t);
    int status = dna_get(book, u"D1#", &t);
    if (status == DNA_OK) {
        printf("D1# has %u rows\n", t->rows);
        dna_free(t);
    } else {
        char msg[256];
        const dna_char *why = dna_last_error(engine);
        if (dna_to_utf8(why, dna_length(why), msg, sizeof msg, NULL)) return 1;
        printf("D1# status %d, %s\n", status, msg);
    }
    dna_engine_free(engine);
    return 0;
}
