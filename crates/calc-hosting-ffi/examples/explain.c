/* One formula, looked into: its value, its steps, what is wrong with it, and help while it is typed.
 * cc explain.c -I<the three include folders> -L<folder of the library> -ldnacalc_formulas */
#include <dnacalc_formulas.h>
#include <stdio.h>
#include <stdlib.h>

static dna_engine *engine;

static void say(FILE *to, const dna_char *text, size_t units) { /* for a terminal, which takes UTF-8 */
    char words[600];
    if (dna_to_utf8(text, units, words, sizeof words, NULL) == DNA_OK) fputs(words, to);
}
static void must(int32_t status) {
    if (status != DNA_OK) {
        const dna_char *why = dna_last_error(engine);
        fprintf(stderr, "DNA Calc (%d): ", status), say(stderr, why, dna_length(why));
        exit(1);
    }
}
static void print(const dna_value *v) {
    if (v->kind == DNA_NUMBER) printf("%.2f", v->as.number);
    else if (v->kind == DNA_TEXT) say(stdout, v->as.text, v->length);
    else if (v->kind == DNA_BOOL) printf(v->as.integer ? "TRUE" : "FALSE");
    else if (v->kind == DNA_ERROR) printf("error %d", (int)v->as.integer);
    else if (v->kind == DNA_MISSING) printf("not needed");
}

int main(void) {
    const dna_char *words = u"=IF(B1>Limit, (B1-Limit)*Rate, 0)";
    dna_formula *tax;
    const dna_table *t;

    must(dna_engine_new(NULL, &engine));
    must(dna_formula_new(engine, words, &tax));
    dna_value income = dna_number(520000), rates[] = {dna_text(u"Limit"), dna_number(370500), dna_text(u"Rate"), dna_number(0.31)};
    must(dna_formula_set(tax, u"B1", &income, 1));
    must(dna_formula_set(tax, u"Rates!A1:B2", rates, 4));
    must(dna_formula_name(tax, u"Limit", u"=Rates!$B$1"));
    must(dna_formula_name(tax, u"Rate", u"=Rates!$B$2"));

    must(dna_formula_shown(tax, u"#,##0.00", &t));
    say(stdout, words, dna_length(words)), printf(" is shown as "), print(t->cells), putchar('\n');
    dna_free(t);

    must(dna_formula_steps(tax, &t));
    for (const dna_value *step = t->cells; step < t->cells + 4 * t->rows; step += 4) {
        printf("%*s", 2 * (int)step[2].as.number + 2, "");
        say(stdout, words + (int)step[0].as.number, (size_t)step[1].as.number);
        printf(" = "), print(&step[3]), putchar('\n');
    }
    dna_free(t);

    /* B1-Limit begins at place 15 and is 8 long. */
    must(dna_formula_part(tax, 15, 8, &t));
    printf("F9 on B1-Limit: "), print(t->cells), putchar('\n');
    dna_free(t);

    must(dna_formula_text(tax, u"=SUM(B1, , (2)"));
    must(dna_formula_problems(tax, &t));
    for (const dna_value *row = t->cells; row < t->cells + 3 * t->rows; row += 3)
        printf("at %d: ", (int)row[0].as.number), print(&row[2]), putchar('\n');
    dna_free(t);

    must(dna_complete(engine, u"=XLO", 4, &t));
    for (const dna_value *row = t->cells; row < t->cells + 5 * t->rows; row += 5)
        print(&row[0]), printf(": "), print(&row[2]), putchar('\n');
    dna_free(t);

    dna_engine_free(engine);
    return 0;
}
