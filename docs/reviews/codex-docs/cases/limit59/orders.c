#include <dnacalc.h>
#include <stdio.h>

int main(void) {
    const dna_char *input[] = {u"grow-custom.xlsx", u"grow-whole.xlsx",
        u"ready-custom.xlsx", u"ready-whole.xlsx", u"range-custom.xlsx", u"range-whole.xlsx"};
    const dna_char *output[] = {u"c-grow-custom.xlsx", u"c-grow-whole.xlsx",
        u"c-ready-custom.xlsx", u"c-ready-whole.xlsx", u"c-range-custom.xlsx", u"c-range-whole.xlsx"};
    for (int i = 0; i < 6; ++i) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *invoice;
        if (dna_engine_new(NULL, &engine) != DNA_OK ||
            dna_workbook_open(engine, input[i], &book) != DNA_OK) return 1;
        int status = dna_enter(book, u"A5", u"6");
        if (dna_get(book, u"E10", &invoice) != DNA_OK ||
            invoice->cells[0].kind != DNA_NUMBER) return 2;
        printf("%d status %d invoice %.2f\n", i+1, status, invoice->cells[0].as.number);
        dna_free(invoice);
        if (dna_workbook_save(book, output[i]) != DNA_OK) return 3;
        dna_engine_free(engine);
    }
}
