/* Excel's functions alone: a mortgage, and a price list looked up.
 * cc mortgage.c -I<the three include folders> -L<folder of the library> -ldnacalc_functions */
#include <dnacalc_functions.h>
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
static dna_value rows_of(uint16_t kind, const dna_table *t) { dna_value v = {0}; v.kind = kind; v.as.array = t; return v; }

static void call(const char *label, const char *function, const dna_value *arguments, uint32_t count) {
    const dna_table *t;
    must(dna_call(engine, function, arguments, count, &t));
    printf("%s:", label);
    for (uint32_t i = 0; i < t->rows * t->columns; i++) putchar(' '), print(&t->cells[i]);
    putchar('\n');
    dna_free(t);
}

int main(void) {
    must(dna_engine_new(NULL, &engine));

    dna_value loan[] = {number(0.0925 / 12), number(240), number(-250000)};
    call("payment", "PMT", loan, 3);

    /* An array of rates gives an array of payments, as in a formula. */
    dna_value three[] = {number(0.08 / 12), number(0.09 / 12), number(0.10 / 12)};
    dna_table rates = {1, 3, three};
    loan[0] = rows_of(DNA_ARRAY, &rates);
    call("at 8%, 9%, 10%", "PMT", loan, 3);

    /* DNA_RANGE: the values are cells. */
    dna_value names[] = {text("bread"), text("milk"), text("rice")}, amounts[] = {number(18.5), number(21.99), number(34)};
    dna_table items = {3, 1, names}, prices = {3, 1, amounts};
    dna_value find[] = {text("MILK"), rows_of(DNA_RANGE, &items), rows_of(DNA_RANGE, &prices)};
    call("milk", "XLOOKUP", find, 3);
    dna_value count[] = {rows_of(DNA_RANGE, &prices), text(">20")};
    call("over 20", "COUNTIF", count, 2);
    find[0] = text("tea");
    call("no such item", "XLOOKUP", find, 3);
    dna_value date[] = {number(46380), text("dddd d mmmm yyyy")};
    call("in words", "TEXT", date, 2);

    dna_engine_free(engine);
    return 0;
}
