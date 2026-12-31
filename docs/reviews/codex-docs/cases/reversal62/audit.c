#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>

int main(void) {
    const dna_char *files[] = {u"returned.xlsx", u"partial.xlsx", u"kept.xlsx"};
    const dna_char *cells[] = {u"D3", u"D4", u"D5", u"D6"};
    for (int i = 0; i < 3; ++i) {
        dna_engine *engine;
        dna_workbook *book;
        assert(dna_engine_new(NULL, &engine) == DNA_OK);
        assert(dna_workbook_open(engine, files[i], &book) == DNA_OK);
        for (int j = 0; j < 4; ++j) {
            const dna_table *steps, *result;
            assert(dna_workbook_steps(book, cells[j], &steps) == DNA_OK);
            assert(steps->rows == 4 && steps->columns == 4);
            dna_value args[] = {steps->cells[3], steps->cells[7], steps->cells[11]};
            assert(args[2].kind == DNA_ARRAY);
            assert(steps->cells[15].kind == DNA_NUMBER);
            const dna_char *function = j < 2 ? u"SUMIF" : u"AVERAGEIF";
            assert(dna_call(engine, function, args, 3, &result) == DNA_OK);
            assert(result->cells[0].kind == DNA_NUMBER);
            printf("D%d rows %d total %g from steps %g\n", j+3,
                   (int)args[2].as.array->rows, steps->cells[15].as.number,
                   result->cells[0].as.number);
            dna_free(result);
            dna_free(steps);
        }
        dna_engine_free(engine);
    }
}
