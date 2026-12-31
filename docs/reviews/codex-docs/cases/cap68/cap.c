#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void must(int status) {
    if (status != DNA_OK) { fprintf(stderr,"status %d\n", status); exit(1); }
}
int main(void) {
    for (int copy=0;copy<2;copy++) {
        dna_engine *e;
        dna_workbook *b;
        const dna_table *range,*rule,*formula,*bill;
        must(dna_engine_new(NULL,&e));
        must(dna_workbook_open(e,u"base.xlsx",&b));
        must(dna_calculate(b,1));
        dna_value address=dna_text(u"E2");
        must(dna_member(b,0,u"Range",DNA_GET,&address,1,&range));
        uint64_t cell=range->cells[0].as.object;
        must(dna_member(b,cell,u"Validation",DNA_GET,NULL,0,&rule));
        uint64_t validation=rule->cells[0].as.object;
        must(dna_workbook_formula(b,u"E3",&formula));
        dna_value args[]={dna_number(1),dna_number(1),dna_number(8),copy ? formula->cells[0] : dna_text(u"=E3")};
        must(dna_member(b,validation,u"Add",DNA_CALL,args,4,NULL));
        int status=dna_enter(b,u"E2",u"10");
        must(dna_get(b,u"E7",&bill));
        printf("copy %d entry status %d invoice %.0f\n",copy,status,bill->cells[0].as.number);
        must(dna_workbook_save(b,copy?u"c-copy.xlsx":u"c-cell.xlsx"));
        dna_free(bill);
        dna_free(formula);
        dna_free(rule);
        dna_free(range);
        dna_release(b,validation);
        dna_release(b,cell);
        dna_engine_free(e);
    }
    return 0;
}
