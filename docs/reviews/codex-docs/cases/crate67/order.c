#include <stdio.h>
#include <assert.h>
#include <dnacalc.h>

#define check(action) assert((action) == DNA_OK)
int main(void) {
    dna_engine *e;
    dna_workbook *b;
    check(dna_engine_new(NULL, &e));
    check(dna_workbook_open(e, u"milk.xlsx", &b));
    const dna_table *items, *amounts;
    check(dna_get(b,u"A2:A3",&items));
    check(dna_get(b,u"B2:C3",&amounts));
    for (int i = 0; i < 3; i++) {
        const dna_table *flags, *order, *out, *total, *sheet;
        check(dna_enter(b,u"D3",i == 1 ? u"TRUE" : u"FALSE"));
        check(dna_calculate(b,1));
        check(dna_get(b,u"D2:D3",&flags));
        check(dna_get(b,u"B5:B9",&sheet));
        dna_value choose[] = {dna_array(items), dna_array(flags)};
        check(dna_call(e,u"FILTER",choose,2,&order));
        printf("Items %d, sheet", (int)order->rows);
        for (int j=0; j<5; ++j) {
            assert(sheet->cells[j].kind == DNA_NUMBER);
            printf(" %.0f",sheet->cells[j].as.number);
        }
        puts("");
        for (int single=0; single<=1; ++single) {
            double bill = 0;
            for (int k=0; k<(single ? order->rows : 1); ++k) {
                dna_value keys = single ? order->cells[k] : dna_array(order);
                dna_value lookup[] = {keys, dna_array(items), dna_array(amounts)};
                check(dna_call(e,u"XLOOKUP",lookup,3,&out));
                printf("%dx%d ",(int)out->rows,(int)out->columns);
                dna_value values = dna_array(out);
                check(dna_call(e,u"SUM",&values,1,&total));
                assert(total->cells[0].kind == DNA_NUMBER);
                bill += total->cells[0].as.number;
                dna_free(total);
                dna_free(out);
            }
            printf("%s %.0f\n", single ? "each" : "array", bill);
        }
        dna_free(sheet);
        dna_free(order);
        dna_free(flags);
    }
    dna_free(amounts);
    dna_free(items);
    dna_engine_free(e);
}
