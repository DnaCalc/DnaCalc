#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

#define check(call) do { if ((call) != DNA_OK) exit(1); } while (0)

static void show(const char *label, dna_value value) {
    if (value.kind == DNA_NUMBER) {
        printf("%s %.2f\n", label, value.as.number);
    } else if (value.kind == DNA_TEXT) {
        char text[256];
        check(dna_to_utf8(value.as.text, value.length, text, sizeof text, NULL));
        printf("%s %s\n", label, text);
    } else exit(2);
}

int main(void) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *formula, *steps, *result;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"review.xlsx", &book));
    check(dna_calculate(book, 1));
    check(dna_get(book, u"B2", &result));
    show("Before", result->cells[0]);
    dna_free(result);
    check(dna_workbook_steps(book, u"B2", &steps));
    if (steps->columns != 4) return 3;
    for (unsigned i = 0; i < steps->rows; ++i) {
        const dna_value *step = &steps->cells[4*i];
        if (step[2].as.number == 0) show("Explanation", step[3]);
    }
    dna_free(steps);
    check(dna_workbook_formula(book, u"B2", &formula));
    show("Formula", formula->cells[0]);
    check(dna_enter(book, u"B2", formula->cells[0].as.text));
    dna_free(formula);
    check(dna_calculate(book, 1));
    check(dna_get(book, u"B2", &result));
    show("After", result->cells[0]);
    dna_free(result);
    check(dna_workbook_save(book, u"c.xlsx"));
    dna_engine_free(engine);
    return 0;
}
