#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *result;
    assert(dna_engine_new(NULL, &engine) == DNA_OK);
    assert(dna_workbook_new(engine, &book) == DNA_OK);
    dna_value sales[] = {dna_number(100), dna_number(200), dna_number(300)};
    dna_value cost = dna_number(75);
    assert(!dna_set(book, u"B1:B3", sales, 3));
    assert(!dna_set(book, u"X1", &cost, 1));
    const dna_char *weekly[] = {u"=LET(x,B1,y,B3,SUM(x:y))", u"=LET(first,B1,last,B3,SUM(first:last))"};
    for (int i = 0; i < 2; i++) {
        dna_formula *f;
        assert(!dna_formula_new(engine, weekly[i], &f));
        assert(!dna_formula_set(f, u"B1:B3", sales, 3));
        assert(!dna_formula_set(f, u"X1", &cost, 1));
        assert(!dna_formula_value(f, &result));
        printf("preview %g ", result->cells[0].as.number);
        dna_free(result);
        assert(!dna_enter(book, u"D1", weekly[i]));
        assert(!dna_get(book, u"D1", &result));
        printf("workbook %g\n", result->cells[0].as.number);
        dna_free(result);
    }
    dna_value entries[] = {dna_number(100), dna_number(900), dna_number(200)};
    assert(!dna_set(book, u"A1:A3", entries, 3));
    const dna_char *totals[] = {u"=SUM((A1,A3))", u"=SUM(A1,A3)"};
    for (int i = 0; i < 2; i++) {
        assert(!dna_enter(book, u"B1", totals[i]));
        assert(!dna_get(book, u"B1", &result));
        printf("total %g ", result->cells[0].as.number);
        dna_free(result);
        int status = dna_workbook_steps(book, u"B1", &result);
        printf("steps status %d ", status);
        if (status) {
            const dna_char *why = dna_last_error(engine);
            char message[300];
            assert(!dna_to_utf8(why, dna_length(why), message, sizeof message, NULL));
            puts(message);
        } else {
            printf("%d rows\n", (int)result->rows);
            dna_free(result);
        }
    }
    dna_engine_free(engine);
}
