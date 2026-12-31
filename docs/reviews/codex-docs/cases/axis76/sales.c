#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static dna_workbook *book;
static void check(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "Unexpected status %d\n", status);
        exit(1);
    }
}
static uint64_t object(uint64_t parent, const dna_char *name, int index) {
    const dna_table *answer;
    dna_value n = dna_number(index);
    check(dna_member(book, parent, name, index ? DNA_CALL : DNA_GET,
                     index ? &n : NULL, index ? 1 : 0, &answer));
    assert(answer->cells[0].kind == DNA_OBJECT);
    uint64_t id = answer->cells[0].as.object;
    dna_free(answer);
    return id;
}
static void run(const dna_char *file, const dna_char *member, int setting) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"sales.xlsx", &book));
    dna_value change = dna_number(420);
    check(dna_set(book, u"C4", &change, 1));
    uint64_t sheet = object(0, u"ActiveSheet", 0);
    uint64_t item = object(sheet, u"ChartObjects", 1);
    uint64_t chart = object(item, u"Chart", 0);
    uint64_t sales = object(chart, u"SeriesCollection", 2);
    if (member) {
        dna_value value = dna_number(setting);
        int status = dna_member(book, sales, member, DNA_PUT, &value, 1, NULL);
        if (status != DNA_OK) {
            char words[300];
            const dna_char *why = dna_last_error(engine);
            check(dna_to_utf8(why, dna_length(why), words, sizeof words, NULL));
            printf("status %d, %s\n", status, words);
        }
    }
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, file));
    dna_release(book, sales);
    dna_release(book, chart);
    dna_release(book, item);
    dna_release(book, sheet);
    dna_engine_free(engine);
}
int main(void) {
    run(u"c-keep.xlsx", NULL, 0);
    run(u"c-axis.xlsx", u"AxisGroup", 2);
    run(u"c-line.xlsx", u"ChartType", 4);
    run(u"c-invalid.xlsx", u"AxisGroup", 3);
}
