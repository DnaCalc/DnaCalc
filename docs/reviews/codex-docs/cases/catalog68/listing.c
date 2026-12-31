#include <dnacalc.h>
#include <stdio.h>

#define check(action) do { if ((action) != DNA_OK) return 1; } while (0)
int main(void) {
    const dna_char *names[] = {u"c-product.xlsx", u"c-price.xlsx", u"c-both.xlsx", u"c-values.xlsx"};
    for (int mode=0; mode<4; mode++) {
        dna_engine *e;
        dna_workbook *b;
        check(dna_engine_new(NULL,&e));
        check(dna_workbook_open(e,u"order.xlsx",&b));
        dna_value row[] = {dna_text(u"Tea"),dna_number(65)};
        if (mode==1) check(dna_enter(b,u"B4",u"=E8+5"));
        if (mode<2) check(dna_set(b,u"A4",row,1));
        if (mode==2) check(dna_enter(b,u"A4",u"Tea"));
        if (mode==0 || mode==2) check(dna_enter(b,u"B4",u"=E8+5"));
        if (mode==3) check(dna_set(b,u"A4:B4",row,2));
        const dna_table *t;
        check(dna_get(b,u"E5:E7",&t));
        for (int k=0; k<3; ++k) printf("%.0f ",t->cells[k].as.number);
        puts("");
        dna_free(t);
        check(dna_workbook_save(b,names[mode]));
        dna_engine_free(e);
    }
}
