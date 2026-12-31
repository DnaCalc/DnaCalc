#include <stdio.h>
#include <assert.h>
#include <dnacalc.h>

#define check(action) assert((action) == DNA_OK)
static void show(dna_value v) {
    if (v.kind == DNA_ERROR) printf(" error %d", (int)v.as.integer);
    else { assert(v.kind == DNA_NUMBER); printf(" %.0f", v.as.number); }
}
int main(void) {
    const dna_char *files[] = {u"order.xlsx",u"higher.xlsx",u"pending.xlsx"};
    const dna_char *cells[] = {u"C2:C4",u"A2:A3",u"B2:B3",u"E2",u"D2:D4",u"B6:B10"};
    for (int i=0; i<3; ++i) {
        dna_engine *e;
        dna_workbook *b;
        const dna_table *t[6], *prices, *bill;
        check(dna_engine_new(NULL,&e));
        check(dna_workbook_open(e,files[i],&b));
        check(dna_calculate(b,1));
        for (int j=0; j<6; ++j) check(dna_get(b,cells[j],&t[j]));
        dna_value lookup[] = {dna_array(t[0]),dna_array(t[1]),dna_array(t[2]),t[3]->cells[0]};
        check(dna_call(e,u"XLOOKUP",lookup,4,&prices));
        dna_value order[] = {dna_array(t[4]),dna_array(prices)};
        check(dna_call(e,u"SUMPRODUCT",order,2,&bill));
        printf("direct");
        show(bill->cells[0]);
        printf(" sheet");
        for (int j=0; j<5; ++j) show(t[5]->cells[j]);
        puts("");
        dna_free(prices);
        dna_free(bill);
        for (int j=0; j<6; ++j) dna_free(t[j]);
        dna_engine_free(e);
    }
}
