#include <dnacalc_functions.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    const dna_table *answer;
    const double amounts[] = {1200,1200.50,1201.50};
    if (dna_engine_new(NULL, &engine) != DNA_OK) return 1;
    for (int i=0; i<3; ++i) {
        dna_value args[] = {dna_number(0),dna_number(4),dna_number(-amounts[i])};
        if (dna_call(engine,u"PMT",args,3,&answer) != DNA_OK) return 1;
        if (answer->cells[0].kind != DNA_NUMBER) return 1;
        double payment = answer->cells[0].as.number;
        printf("%g %.3f %.2f\n",amounts[i],payment,payment);
        dna_free(answer);
    }
    dna_engine_free(engine);
    return 0;
}
