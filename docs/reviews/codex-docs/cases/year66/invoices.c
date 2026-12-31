#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

#define check(call) do { if ((call) != DNA_OK) exit(1); } while (0)
static double amount(dna_value x) {
    if (x.kind != DNA_NUMBER) exit(2);
    return x.as.number;
}
int main(void) {
    const dna_char *files[] = {u"batch2026.xlsx", u"prior2026.xlsx", u"tag2026.xlsx"};
    const char *names[] = {"batch","prior","tag"};
    double noon[] = {46387.5,46388.5,46753.5};
    for (int i=0; i<3; ++i) for (int j=0; j<3; ++j) {
        dna_settings settings = {.size=sizeof settings, .now=noon[j], .processor=DNA_PROCESSOR_AMD};
        dna_engine *e;
        dna_workbook *b;
        const dna_table *ids, *charges, *totals, *out;
        check(dna_engine_new(&settings,&e));
        check(dna_workbook_open(e,files[i],&b));
        check(dna_calculate(b,1));
        check(dna_get(b,u"A2:A3",&ids));
        check(dna_get(b,u"B2:B3",&charges));
        check(dna_get(b,u"B4:D4",&totals));
        printf("%s %d",names[i],2026+j);
        for (int k=0; k<3; ++k) printf(" %.0f",amount(totals->cells[k]));
        for (int lookup=0; lookup<=1; ++lookup) for (int k=0; k<2; ++k) {
            dna_value args[] = {dna_range(ids),ids->cells[k],dna_range(charges)};
            if (lookup) {args[0]=ids->cells[k]; args[1]=dna_range(ids);}
            check(dna_call(e,lookup ? u"XLOOKUP" : u"SUMIF",args,3,&out));
            printf(" %.0f",amount(out->cells[0]));
            dna_free(out);
        }
        puts("");
        dna_free(totals);
        dna_free(charges);
        dna_free(ids);
        dna_engine_free(e);
    }
}
