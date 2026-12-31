#include <dnacalc_functions.h>
#include <stdio.h>

int main(void) {
    unsigned seeds[] = {0, 1, 7};
    for (int i = 0; i < 3; i++) {
        dna_engine *engine;
        dna_settings settings = {.size = sizeof settings, .locale = u"en-US", .now = 46380,
            .processor = DNA_PROCESSOR_AMD, .seed = seeds[i], .excel_version = 2611};
        if (dna_engine_new(&settings, &engine) != DNA_OK) return 1;
        dna_value args[] = {dna_number(1), dna_number(1000)};
        printf("%u", seeds[i]);
        for (int j = 0; j < 12; j++) {
            const dna_table *answer;
            if (dna_call(engine, u"RANDBETWEEN", args, 2, &answer) != DNA_OK) return 2;
            printf(" %.0f", answer->cells[0].as.number);
            dna_free(answer);
        }
        printf("\n");
        dna_engine_free(engine);
    }
}
