/* Compare the PMT tutorial's printed figure with the kind of value it got. */
#include <dnacalc_functions.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    const dna_table *answer;
    dna_settings settings = {.size = sizeof settings, .locale = u"en-US", .processor = DNA_PROCESSOR_AMD};
    if (dna_engine_new(&settings, &engine) != DNA_OK) return 1;
    dna_value terms[] = {dna_number(240), dna_number(0), dna_empty(), dna_text(u"pending"), dna_text(u"240")};
    for (int i = 0; i < 5; ++i) {
        dna_value given[] = {dna_number(0.0925 / 12), terms[i], dna_number(-250000)};
        int status = dna_call(engine, u"PMT", given, 3, &answer);
        if (status != DNA_OK) return 2;
        printf("%d  DNA_OK  %.2f  ", i, answer->cells[0].as.number);
        const dna_value *cell = answer->cells;
        if (cell->kind == DNA_ERROR) printf("error %d\n", (int)cell->as.integer);
        else printf("kind %d\n", (int)cell->kind);
        dna_free(answer);
    }
    dna_engine_free(engine);
    return 0;
}
