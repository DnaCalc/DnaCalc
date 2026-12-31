#include <stdio.h>
#include <dnacalc_functions.h>
int main(void) {
    dna_engine *engine;
    if (dna_engine_new(NULL, &engine) != DNA_OK) return 1;
    dna_value data[] = {dna_number(100), dna_number(200), dna_number(300),
                        dna_number(500), dna_number(1000), dna_number(1500)};
    dna_table prices = {2, 3, data};
    dna_value args[] = {dna_number(250), dna_array(&prices), dna_number(2), dna_missing()};
    for (int i = 0; i < 4; i++) {
        const dna_table *answer;
        if (i >= 2) args[3] = dna_bool(i == 3);
        if (dna_call(engine, u"HLOOKUP", args, i == 0 ? 3 : 4, &answer) != DNA_OK) return 2;
        dna_value result = answer->cells[0];
        if (result.kind == DNA_ERROR) printf("error %d\n", (int)result.as.integer);
        else printf("%g\n", result.as.number);
        dna_free(answer);
    }
    dna_engine_free(engine);
}
