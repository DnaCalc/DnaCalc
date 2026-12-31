#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static dna_engine *engine;

static void check(int status) {
    if (status == DNA_OK) return;
    fprintf(stderr, "refused with status %d\n", status);
    exit(1);
}

static void show(const char *label, dna_value v) {
    printf("  %s ", label);
    if (v.state == DNA_UNSUPPORTED) printf("unsupported");
    else if (v.kind == DNA_NUMBER) printf("%.2f", v.as.number);
    else if (v.kind == DNA_ERROR) printf("error %d", (int)v.as.integer);
    else if (v.kind == DNA_EMPTY) printf("empty");
    else printf("kind %d", v.kind);
}

static void quote(const char *label, const dna_char *price, int save) {
    dna_workbook *source, *order;
    const dna_table *items, *result;
    const dna_char *total = u"=SUM(A1:A3)*0.9";
    dna_value amounts[] = {dna_number(100), dna_empty(), dna_number(400)};
    check(dna_workbook_new(engine, &source));
    check(dna_set(source, u"A1:A3", amounts, 3));
    if (price) check(dna_enter(source, u"A2", price));
    check(dna_enter(source, u"B1", total));
    check(dna_get(source, u"A1:A3", &items));
    printf("%s", label);
    show("A2", items->cells[1]);
    check(dna_get(source, u"B1", &result));
    show("source", result->cells[0]);
    dna_free(result);

    dna_value column = dna_range(items);
    check(dna_call(engine, u"SUM", &column, 1, &result));
    show("before discount", result->cells[0]);
    dna_free(result);

    dna_formula *preview;
    check(dna_formula_new(engine, total, &preview));
    check(dna_formula_set(preview, u"A1:A3", items->cells, 3));
    check(dna_formula_problems(preview, &result));
    printf("  problems %u", result->rows);
    dna_free(result);
    check(dna_formula_value(preview, &result));
    show("preview", result->cells[0]);
    dna_free(result);
    dna_formula_free(preview);

    check(dna_workbook_new(engine, &order));
    check(dna_set(order, u"A1:A3", items->cells, 3));
    dna_free(items);
    check(dna_enter(order, u"B1", total));
    check(dna_get(order, u"B1", &result));
    show("order", result->cells[0]);
    dna_free(result);
    putchar('\n');
    if (save) check(dna_workbook_save(order, u"order.xlsx"));
    dna_workbook_close(order);
    dna_workbook_close(source);
}

int main(void) {
    check(dna_engine_new(NULL, &engine));
    quote("literal", u"200", 0);
    quote("formula", u"=100*2", 0);
    quote("blank", NULL, 0);
    quote("error", u"=1/0", 0);
    quote("unavailable", u"=STOCKHISTORY(\"MSFT\", 46000)", 1);
    dna_engine_free(engine);
}
