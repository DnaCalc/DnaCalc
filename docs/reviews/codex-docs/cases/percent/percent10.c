#include <dnacalc.h>
#include <stdio.h>
int main(void) {
    for (int sign = 0; sign <= 1; ++sign) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *answer;
        if (dna_engine_new(NULL, &engine) != DNA_OK ||
            dna_workbook_open(engine, u"percent.xlsx", &book) != DNA_OK ||
            dna_enter(book, u"B3", sign ? u"12%" : u"12") != DNA_OK ||
            dna_get(book, u"B3:B4", &answer) != DNA_OK) return 1;
        if (answer->cells[0].kind != DNA_NUMBER || answer->cells[1].kind != DNA_NUMBER) return 1;
        printf("%.2f %.2f\n", answer->cells[0].as.number, answer->cells[1].as.number);
        dna_free(answer);
        if (dna_workbook_save(book, sign ? u"c-sign.xlsx" : u"c-bare.xlsx") != DNA_OK) return 1;
        dna_engine_free(engine);
    }
}
