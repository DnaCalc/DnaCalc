#include <dnacalc_functions.h>
#include <stdio.h>
#include <assert.h>

int main(void) {
    dna_engine *engine;
    assert(dna_engine_new(NULL, &engine) == DNA_OK);
    dna_value receipts[] = {dna_text(u"24 Dec 2026"), dna_number(200), dna_number(125)};
    dna_value include[] = {dna_number(0), dna_number(0), dna_number(0)};
    dna_table values = {3, 1, receipts}, mask = {3, 1, include};
    for (int i = 0; i < 3; ++i) {
        include[i] = dna_number(1);
        dna_value args[] = {dna_array(&values), dna_array(&mask)};
        const dna_table *selected, *total;
        assert(dna_call(engine, u"FILTER", args, 2, &selected) == DNA_OK);
        dna_value group = dna_array(selected);
        assert(dna_call(engine, u"SUM", &group, 1, &total) == DNA_OK);
        assert(total->cells[0].kind == DNA_NUMBER);
        printf("%u rows, array %.0f\n", selected->rows, total->cells[0].as.number);
        dna_free(total);
        if (selected->rows == 1) {
            assert(dna_call(engine, u"SUM", selected->cells, 1, &total) == DNA_OK);
            assert(total->cells[0].kind == DNA_NUMBER);
            printf("single item %.0f\n", total->cells[0].as.number);
            dna_free(total);
        }
        dna_free(selected);
    }
    dna_engine_free(engine);
}
