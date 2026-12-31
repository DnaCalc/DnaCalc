#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void check(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "status %d\n", status);
        exit(1);
    }
}
static double number(dna_engine *engine, const dna_char *function, dna_value *arg, int count) {
    const dna_table *out;
    check(dna_call(engine, function, arg, count, &out));
    if (out->cells[0].kind != DNA_NUMBER) exit(2);
    double result = out->cells[0].as.number;
    dna_free(out);
    return result;
}
int main(void) {
    const dna_char *locales[] = {u"de-DE", u"en-GB"};
    const dna_char *files[] = {u"de-DE.xlsx", u"en-GB.xlsx"};
    for (int i = 0; i < 2; i++) {
        dna_settings settings = {.size = sizeof settings, .locale = locales[i]};
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *dates, *amounts, *last;
        check(dna_engine_new(&settings, &engine));
        check(dna_workbook_open(engine, files[i], &book));
        check(dna_calculate(book, 1));
        check(dna_get(book, u"A2:A13", &dates));
        check(dna_get(book, u"B2:B13", &amounts));
        check(dna_get(book, u"C13:G13", &last));
        dna_value label = last->cells[0];
        printf("December serial %g. ", number(engine, u"DATEVALUE", &label, 1));
        dna_value args[] = {dna_range(amounts), dna_range(dates),
                            dna_text(i ? u"<=24 December 2028" : u"<=24 Dezember 2028")};
        printf("SUMIFS on sheet %g, direct %g, ", last->cells[2].as.number,
               number(engine, u"SUMIFS", args, 3));
        args[2] = dna_text(u"<=47111");
        printf("by serial %g\n", number(engine, u"SUMIFS", args, 3));
        dna_free(last);
        dna_free(amounts);
        dna_free(dates);
        dna_engine_free(engine);
    }
    return 0;
}
