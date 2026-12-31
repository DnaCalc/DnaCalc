#include <dnacalc_formulas.h>
#include <stdio.h>
#include <assert.h>

int main(void) {
    dna_engine *engine;
    assert(dna_engine_new(NULL, &engine) == DNA_OK);
    for (int approved = 0; approved <= 1; approved++) {
        dna_formula *total;
        const dna_table *steps, *part, *result;
        const dna_char *formula = u"=IFERROR(SUM(TAKE(B2:B4,IF(D1,D2,),1)),0)";
        const unsigned start = dna_length(u"=IFERROR(SUM(TAKE(B2:B4,");
        const unsigned length = dna_length(u"IF(D1,D2,)");
        dna_value amounts[] = {dna_number(75), dna_number(250), dna_number(330)};
        dna_value inputs[] = {dna_bool(approved), dna_number(2)};
        assert(dna_formula_new(engine, formula, &total) == DNA_OK);
        assert(dna_formula_set(total, u"B2:B4", amounts, 3) == DNA_OK);
        assert(dna_formula_set(total, u"D1:D2", inputs, 2) == DNA_OK);
        assert(dna_formula_value(total, &result) == DNA_OK);
        assert(result->cells[0].kind == DNA_NUMBER);
        printf("Approve %d, total %.0f\n", approved, result->cells[0].as.number);
        dna_free(result);
        assert(dna_formula_steps(total, &steps) == DNA_OK);
        for (unsigned r = 0; r < steps->rows; r++) {
            const dna_value *s = &steps->cells[4*r];
            if (s[0].as.number != start || s[1].as.number != length) continue;
            if (s[3].kind == DNA_MISSING) puts("IF(D1,D2,) = not needed");
            if (s[3].kind == DNA_NUMBER) printf("IF(D1,D2,) = %.0f\n", s[3].as.number);
        }
        dna_free(steps);
        assert(dna_formula_part(total, start, length, &part) == DNA_OK);
        assert(part->cells[0].kind == DNA_NUMBER);
        printf("F9 gives %.0f\n", part->cells[0].as.number);
        dna_free(part);
    }
    dna_engine_free(engine);
}
