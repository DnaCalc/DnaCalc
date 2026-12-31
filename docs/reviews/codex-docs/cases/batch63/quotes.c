#include <assert.h>
#include <stdio.h>
#include <dnacalc_functions.h>

int main(void) {
    dna_engine *engine;
    assert(dna_engine_new(NULL, &engine) == DNA_OK);
    dna_value monthly[] = {dna_number(0.08/12), dna_number(0.09/12), dna_number(0.10/12)};
    for (unsigned n = 3; n > 0; --n) {
        dna_table rates = {1, n, monthly + (3-n)};
        dna_value loan[] = {dna_array(&rates), dna_number(240), dna_number(-250000)};
        const dna_table *payments, *count;
        assert(dna_call(engine, u"PMT", loan, 3, &payments) == DNA_OK);
        assert(payments->rows == 1 && payments->columns == n);
        dna_value check[] = {dna_range(payments), dna_text(u">2300")};
        assert(dna_call(engine, u"COUNTIF", check, 2, &count) == DNA_OK);
        assert(count->cells[0].kind == DNA_NUMBER && count->cells[0].as.number == 1);
        printf("%u by %u, last payment %.2f, over 2300: %.0f\n", payments->rows,
               payments->columns, payments->cells[n-1].as.number, count->cells[0].as.number);
        dna_free(count);
        dna_free(payments);
    }
    dna_engine_free(engine);
    return 0;
}
