#include <dnacalc_formulas.h>
#include <stdio.h>
#include <stdlib.h>

static void check(int status) {
    if (status != DNA_OK) exit(1);
}

int main(void) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    dna_value income = dna_number(520000);
    dna_value rates[] = {
        dna_text(u"Year"), dna_number(2025), dna_number(2026),
        dna_text(u"Limit"), dna_number(370500), dna_number(450000),
        dna_text(u"Rate"), dna_number(.31), dna_number(.20)
    };
    for (int i = 0; i < 4; ++i) {
        dna_formula *tax;
        const dna_table *t;
        check(dna_formula_new(engine, i ? u"=IF(B1>Limit, (B1-Limit)*Rate, 0)" :
            u"=IF(B1>Rates!C$2, (B1-Rates!C$2)*Rates!C$3, 0)", &tax));
        if (i == 2) check(dna_formula_place(tax, u"A1"));
        check(dna_formula_set(tax, u"B1", &income, 1));
        check(dna_formula_set(tax, u"Rates!A1:C3", rates, 9));
        if (i) {
            check(dna_formula_name(tax, u"Limit", i == 3 ? u"=Rates!$C$2" : u"=Rates!C$2"));
            check(dna_formula_name(tax, u"Rate", i == 3 ? u"=Rates!$C$3" : u"=Rates!C$3"));
        }
        check(dna_formula_value(tax, &t));
        if (t->cells[0].kind != DNA_NUMBER) return 2;
        printf("%.2f ", t->cells[0].as.number);
        dna_free(t);
        check(dna_formula_reads(tax, &t));
        for (unsigned j=0; j<t->rows; ++j) {
            char address[80];
            check(dna_to_utf8(t->cells[j].as.text, t->cells[j].length, address, sizeof address, NULL));
            printf("%s ", address);
        }
        dna_free(t);
        check(dna_formula_problems(tax, &t));
        printf("%u problems\n", (unsigned)t->rows);
        dna_free(t);
        dna_formula_free(tax);
    }
    dna_engine_free(engine);
}
