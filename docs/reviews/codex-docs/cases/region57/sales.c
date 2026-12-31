#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void check(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "status %d\n", status);
        exit(1);
    }
}
static uint64_t object(dna_workbook *book, uint64_t owner, const dna_char *member, dna_value *arg) {
    const dna_table *out;
    check(dna_member(book, owner, member, arg ? DNA_CALL : DNA_GET, arg, arg ? 1 : 0, &out));
    if (out->cells[0].kind != DNA_OBJECT) exit(2);
    uint64_t handle = out->cells[0].as.object;
    dna_free(out);
    return handle;
}
int main(void) {
    const dna_char *files[] = {u"original.xlsm", u"missing.xlsm", u"single.xlsm",
                               u"error.xlsm", u"blank.xlsm", u"zero.xlsm"};
    for (int i = 0; i < 6; i++) {
        dna_engine *engine;
        dna_workbook *book;
        const dna_table *source, *values, *sum;
        check(dna_engine_new(NULL, &engine));
        check(dna_workbook_open(engine, files[i], &book));
        check(dna_calculate(book, 1));
        check(dna_get(book, u"B5:F5", &source));
        dna_value name = dna_text(u"Region chart"), first = dna_number(1);
        uint64_t sheet = object(book, 0, u"ActiveSheet", NULL);
        uint64_t frame = object(book, sheet, u"ChartObjects", &name);
        uint64_t chart = object(book, frame, u"Chart", NULL);
        uint64_t series = object(book, chart, u"SeriesCollection", &first);
        check(dna_member(book, series, u"Values", DNA_GET, NULL, 0, &values));
        if (values->columns != 4 || values->rows != 1) return 3;
        const dna_value *a = source->cells, *b = values->cells;
        printf("%d. Q1 kind/state on sheet %d/%d, on chart %d/%d. ", i+1,
               a->kind, a->state, b->kind, b->state);
        dna_value data = dna_array(values);
        check(dna_call(engine, u"SUM", &data, 1, &sum));
        if (sum->cells[0].kind == DNA_NUMBER) printf("Total %g\n", sum->cells[0].as.number);
        else printf("Total kind %d\n", sum->cells[0].kind);
        dna_free(sum);
        dna_free(values);
        dna_free(source);
        dna_release(book, series);
        dna_release(book, chart);
        dna_release(book, frame);
        dna_release(book, sheet);
        dna_engine_free(engine);
    }
    return 0;
}
