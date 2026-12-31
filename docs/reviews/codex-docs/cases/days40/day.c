#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>
static void must(int status) {
    if (status != DNA_OK) { fprintf(stderr,"status %d\n", status); exit(1); }
}
static uint64_t range(dna_workbook *b, const dna_char *address) {
    const dna_table *obj;
    dna_value target=dna_text(address);
    must(dna_member(b,0,u"Range",DNA_GET,&target,1,&obj));
    if (obj->cells[0].kind != DNA_OBJECT) exit(2);
    uint64_t handle=obj->cells[0].as.object;
    dna_free(obj);
    return handle;
}
int main(void) {
    const dna_char *src[]={u"missing.xlsx",u"waived.xlsx",u"received.xlsx",u"missing.xlsx"};
    const dna_char *dst[]={u"c-missing.xlsx",u"c-waived.xlsx",u"c-received.xlsx",u"c-error.xlsx"};
    for (int i=0;i<4;i++) {
        dna_engine *e;
        dna_workbook *b;
        const dna_table *t,*v;
        must(dna_engine_new(NULL,&e));
        must(dna_workbook_open(e,src[i],&b));
        if (i==3) must(dna_enter(b,u"B3",u"=NA()"));
        must(dna_calculate(b,1));
        uint64_t input=range(b,u"B2:B4"), output=range(b,u"C2:C4");
        must(dna_member(b,input,u"Value2",DNA_GET,NULL,0,&v));
        must(dna_get(b,u"B2:B4",&t));
        if (t->rows!=3 || v->rows!=3 || t->columns!=1 || v->columns!=1) return 3;
        printf("Trial %d. Tuesday kind/state from workbook %d/%d and Value2 %d/%d\n",i,
               t->cells[1].kind,t->cells[1].state,v->cells[1].kind,v->cells[1].state);
        dna_value data=dna_array(v);
        must(dna_member(b,output,u"Value2",DNA_PUT,&data,1,NULL));
        must(dna_set(b,u"D2:D4",t->cells,3));
        must(dna_set(b,u"E2:E4",v->cells,3));
        dna_free(t);
        dna_free(v);
        dna_release(b,input);
        dna_release(b,output);
        must(dna_calculate(b,1));
        must(dna_workbook_save(b,dst[i]));
        dna_engine_free(e);
    }
    return 0;
}
