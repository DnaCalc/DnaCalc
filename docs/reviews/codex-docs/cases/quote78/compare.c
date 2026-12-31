#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void ok(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc status %d\n", status);
        exit(1);
    }
}

static void DNA_API rate_for(void *data, dna_call_context *call,
                             const dna_value *args, uint32_t count) {
    if (count != 1 || args[0].kind != DNA_NUMBER) return;
    dna_value rate = dna_number(args[0].as.number >= 700 ? 0.0925 : 0.115);
    dna_answer(call, &rate);
}

static void check(const dna_char *file, const dna_char *output) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *results;
    ok(dna_engine_new(NULL, &engine));
    ok(dna_define(engine, u"RATE_FOR", rate_for, NULL));
    ok(dna_workbook_open(engine, file, &book));
    ok(dna_calculate(book, 1));
    ok(dna_get(book, u"D3:G5", &results));
    for (int i = 0; i < 12; i++) {
        const dna_value *v = &results->cells[i];
        if (v->kind == DNA_NUMBER) printf("%.4f ", v->as.number);
        else if (v->kind == DNA_ERROR) printf("error %d ", (int)v->as.integer);
        else exit(2);
        if (i % 4 == 3) puts("");
    }
    dna_free(results);
    ok(dna_workbook_save(book, output));
    dna_engine_free(engine);
}

int main(void) {
    check(u"loan.xlsx", u"c-loan.xlsx");
    check(u"direct.xlsx", u"c-direct.xlsx");
    check(u"plain.xlsx", u"c-plain.xlsx");
}
