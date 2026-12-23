/* One formula, looked into: its value, its steps, what is wrong with it, and help while it is typed.
 * cc explain.c -I<the three include folders> -L<folder of the library> -ldnacalc_formulas */
#include <dnacalc_formulas.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static dna_engine *engine;

static void must(int32_t status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc (%d): %s\n", status, dna_last_error(engine));
        exit(1);
    }
}
static dna_value number(double x) { dna_value v = {0}; v.kind = DNA_NUMBER; v.as.number = x; return v; }
static dna_value text(const char *s) { dna_value v = {0}; v.kind = DNA_TEXT; v.length = (uint32_t)strlen(s); v.as.text = s; return v; }
static void print(const dna_value *v) {
    if (v->kind == DNA_NUMBER) printf("%.2f", v->as.number);
    else if (v->kind == DNA_TEXT) printf("%.*s", (int)v->length, v->as.text);
    else if (v->kind == DNA_BOOL) printf(v->as.integer ? "TRUE" : "FALSE");
    else if (v->kind == DNA_ERROR) printf("error %d", (int)v->as.integer);
    else if (v->kind == DNA_MISSING) printf("not needed");
}

int main(void) {
    const char *words = "=IF(B1>Limit, (B1-Limit)*Rate, 0)";
    dna_formula *tax;
    const dna_table *t;

    must(dna_engine_new(NULL, &engine));
    must(dna_formula_new(engine, words, &tax));
    dna_value income = number(520000), rates[] = {text("Limit"), number(370500), text("Rate"), number(0.31)};
    must(dna_formula_set(tax, "B1", &income, 1));
    must(dna_formula_set(tax, "Rates!A1:B2", rates, 4));
    must(dna_formula_name(tax, "Limit", "=Rates!$B$1"));
    must(dna_formula_name(tax, "Rate", "=Rates!$B$2"));

    must(dna_formula_shown(tax, "#,##0.00", &t));
    printf("%s is shown as ", words), print(t->cells), putchar('\n');
    dna_free(t);

    must(dna_formula_steps(tax, &t));
    for (const dna_value *step = t->cells; step < t->cells + 4 * t->rows; step += 4) {
        printf("%*s%.*s = ", 2 * (int)step[2].as.number + 2, "", (int)step[1].as.number, words + (int)step[0].as.number);
        print(&step[3]), putchar('\n');
    }
    dna_free(t);

    must(dna_formula_part(tax, (uint32_t)(strstr(words, "B1-Limit") - words), 8, &t));
    printf("F9 on B1-Limit: "), print(t->cells), putchar('\n');
    dna_free(t);

    must(dna_formula_text(tax, "=SUM(B1, , (2)"));
    must(dna_formula_problems(tax, &t));
    for (const dna_value *row = t->cells; row < t->cells + 3 * t->rows; row += 3)
        printf("at %d: ", (int)row[0].as.number), print(&row[2]), putchar('\n');
    dna_free(t);

    must(dna_complete(engine, "=XLO", 4, &t));
    for (const dna_value *row = t->cells; row < t->cells + 5 * t->rows; row += 5)
        print(&row[0]), printf(": "), print(&row[2]), putchar('\n');
    dna_free(t);

    dna_engine_free(engine);
    return 0;
}
