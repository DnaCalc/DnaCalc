#include <dnacalc.h>
#include <stdio.h>

int main(void) {
    const dna_char *input[] = {u"stop.xlsx", u"warning.xlsx", u"information.xlsx"};
    const dna_char *output[] = {u"c-stop.xlsx", u"c-warning.xlsx", u"c-information.xlsx"};
    for (int i = 0; i < 3; ++i) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *invoice;
        if (dna_engine_new(NULL, &engine) != DNA_OK ||
            dna_workbook_open(engine, input[i], &book) != DNA_OK) return 1;
        int status = dna_enter(book, u"B2", u"10");
        if (dna_get(book, u"D5", &invoice) != DNA_OK ||
            invoice->cells[0].kind != DNA_NUMBER) return 2;
        printf("Style %d, status %d, invoice %.2f\n", i+1, status, invoice->cells[0].as.number);
        dna_free(invoice);
        if (dna_workbook_save(book, output[i]) != DNA_OK) return 3;
        dna_engine_free(engine);
    }
}
