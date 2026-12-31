#include <dnacalc.h>
#include <stdio.h>

int main(void) {
    for (int test = 0; test < 3; ++test) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *values;
        if (dna_engine_new(NULL, &engine) != DNA_OK ||
            dna_workbook_open(engine, u"loan.xlsx", &book) != DNA_OK) return 1;
        dna_value amount = dna_number(275000);
        int status = test == 0 ? dna_set(book, u"B4", &amount, 1)
                               : dna_enter(book, test == 1 ? u"B4" : u"B1", u"275000");
        if (dna_get(book, u"B4:B5", &values) != DNA_OK) return 1;
        printf("status %d   %.2f   %.2f\n", status, values->cells[0].as.number,
               values->cells[1].as.number);
        dna_free(values);
        if (dna_workbook_save(book, test == 0 ? u"c-set.xlsx" :
                              test == 1 ? u"c-enter.xlsx" : u"c-amount.xlsx") != DNA_OK) return 1;
        dna_engine_free(engine);
    }
}
