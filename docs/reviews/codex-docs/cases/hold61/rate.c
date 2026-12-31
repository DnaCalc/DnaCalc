#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>

enum response { silent, blank, error };

static void DNA_API rate_for(void *mode, dna_call_context *call,
                             const dna_value *args, uint32_t count) {
    if (count != 1 || args[0].kind != DNA_NUMBER) return;
    double score = args[0].as.number;
    dna_value answer = dna_number(score >= 700 ? 0.0925 : 0.115);
    if (score >= 680 && score < 700) {
        switch (*(enum response *)mode) {
            case silent: return;
            case blank: answer = dna_empty(); break;
            case error: answer = dna_empty(); answer.kind = DNA_ERROR; answer.as.integer = 2042; break;
        }
    }
    dna_answer(call, &answer);
}

static void quote(enum response mode, const dna_char *file) {
    enum response checked = error;
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *t;
    assert(dna_engine_new(NULL, &engine) == DNA_OK);
    assert(dna_define(engine, u"RATE_FOR", rate_for, &mode) == DNA_OK);
    assert(dna_define(engine, u"CHECKED_RATE", rate_for, &checked) == DNA_OK);
    assert(dna_workbook_open(engine, u"loan.xlsx", &book) == DNA_OK);
    assert(dna_calculate(book, 1) == DNA_OK);
    assert(dna_get(book, u"B6:H6", &t) == DNA_OK);
    for (unsigned i = 0; i < t->columns; ++i) {
        const dna_value *cell = t->cells + i;
        if (cell->kind == DNA_NUMBER) printf("%.2f ", cell->as.number);
        if (cell->kind == DNA_ERROR) printf("error %d ", (int)cell->as.integer);
        if (cell->kind == DNA_BOOL) printf("%s ", cell->as.integer ? "TRUE" : "FALSE");
        if (cell->kind == DNA_TEXT) {
            char label[64];
            assert(dna_to_utf8(cell->as.text, cell->length, label, sizeof label, NULL) == DNA_OK);
            printf("%s ", label);
        }
    }
    puts("");
    dna_free(t);
    assert(dna_workbook_save(book, file) == DNA_OK);
    dna_engine_free(engine);
}

int main(void) {
    quote(silent, u"silent.xlsx");
    quote(blank, u"blank.xlsx");
    quote(error, u"error.xlsx");
}
