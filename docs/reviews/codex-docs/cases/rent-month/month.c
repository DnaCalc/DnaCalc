#include <dnacalc.h>
#include <stdio.h>

int main(void) {
    const dna_char *names[] = {u"Jan.xlsx", u"./Jan.xlsx"};
    for (int i = 0; i < 2; ++i) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *answer;
        if (dna_engine_new(NULL, &engine) != DNA_OK) return 1;
        if (dna_workbook_open(engine, names[i], &book) != DNA_OK ||
            dna_calculate(book, 1) != DNA_OK ||
            dna_get(book, u"E2", &answer) != DNA_OK) return 2;
        if (answer->cells[0].kind != DNA_NUMBER) return 3;
        printf("%sJan.xlsx gives %g\n", i ? "./" : "", answer->cells[0].as.number);
        dna_free(answer);
        dna_engine_free(engine);
    }
    return 0;
}
