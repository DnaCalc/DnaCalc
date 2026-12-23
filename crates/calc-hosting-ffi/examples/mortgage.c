/* Excel's functions alone: a mortgage, and a price list looked up.
 * cc mortgage.c -I<the three include folders> -L<folder of the library> -ldnacalc_functions */
#include <dnacalc_functions.h>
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

static void call(const char *label, const dna_char *function, const dna_value *arguments, uint32_t count) {
    const dna_table *t;
    must(dna_call(engine, function, arguments, count, &t));
    printf("%s:", label);
    for (uint32_t i = 0; i < t->rows * t->columns; i++) putchar(' '), print(&t->cells[i]);
    putchar('\n');
    dna_free(t);
}

int main(void) {
    must(dna_engine_new(NULL, &engine));

    dna_value loan[] = {dna_number(0.0925 / 12), dna_number(240), dna_number(-250000)};
    call("payment", u"PMT", loan, 3);

    /* An array of rates gives an array of payments, as in a formula. */
    dna_value three[] = {dna_number(0.08 / 12), dna_number(0.09 / 12), dna_number(0.10 / 12)};
    dna_table rates = {1, 3, three};
    loan[0] = dna_array(&rates);
    call("at 8%, 9%, 10%", u"PMT", loan, 3);

    /* DNA_RANGE: the values are cells. */
    dna_value names[] = {dna_text(u"bread"), dna_text(u"milk"), dna_text(u"rice")}, amounts[] = {dna_number(18.5), dna_number(21.99), dna_number(34)};
    dna_table items = {3, 1, names}, prices = {3, 1, amounts};
    dna_value find[] = {dna_text(u"MILK"), dna_range(&items), dna_range(&prices)};
    call("milk", u"XLOOKUP", find, 3);
    dna_value count[] = {dna_range(&prices), dna_text(u">20")};
    call("over 20", u"COUNTIF", count, 2);
    find[0] = dna_text(u"tea");
    call("no such item", u"XLOOKUP", find, 3);
    dna_value date[] = {dna_number(46380), dna_text(u"dddd d mmmm yyyy")};
    call("in words", u"TEXT", date, 2);

    dna_engine_free(engine);
    return 0;
}
