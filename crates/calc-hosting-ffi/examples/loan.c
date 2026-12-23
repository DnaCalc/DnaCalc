/* A loan calculation: a workbook as the model, a function of ours in it, and the object model for its looks.
 * cc loan.c -I<the three include folders> -L<folder of the library> -ldnacalc */
#include <dnacalc.h>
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

/* =RATE_FOR(score): our own function, as a cell uses it */
static void DNA_API rate_for(void *user, dna_call_context *call, const dna_value *arguments, uint32_t count) {
    const double *table = user;
    if (count != 1 || arguments[0].kind != DNA_NUMBER) return; /* #VALUE! */
    dna_value rate = number(table[arguments[0].as.number >= 700]);
    dna_answer(call, &rate);
}

int main(void) {
    static const double rates[] = {0.115, 0.0925};
    dna_book *book;
    const dna_table *t;

    must(dna_engine_new(NULL, &engine));
    must(dna_define(engine, "RATE_FOR", rate_for, (void *)rates));
    must(dna_book_new(engine, &book));

    dna_value given[] = {text("Amount"), number(250000), text("Months"), number(240), text("Score"), number(712)};
    must(dna_set(book, "A1:B3", given, 6));
    must(dna_enter(book, "A4", "Payment"));
    must(dna_enter(book, "B4", "=PMT(RATE_FOR(B3)/12, B2, -B1)"));
    must(dna_get(book, "B4", &t));
    printf("payment at 712: %.2f\n", t->cells[0].as.number);
    dna_free(t);

    dna_value score = number(640);
    must(dna_set(book, "B3", &score, 1));
    must(dna_get(book, "B4", &t));
    printf("payment at 640: %.2f\n", t->cells[0].as.number);
    dna_free(t);

    /* How a cell's formula came to its value: start, length, depth and value of each part. */
    const char *profit = "=B4*B2-B1";
    must(dna_enter(book, "B5", profit));
    must(dna_book_steps(book, "B5", &t));
    for (const dna_value *step = t->cells; step < t->cells + 4 * t->rows; step += 4)
        printf("  %.*s = %.2f\n", (int)step[1].as.number, profit + (int)step[0].as.number, step[3].as.number);
    dna_free(t);

    /* Range("A1:A4").Font.Bold = True, as in VBA */
    dna_value cells = text("A1:A4"), yes = {0};
    yes.kind = DNA_BOOL;
    yes.as.integer = 1;
    must(dna_member(book, 0, "Range", DNA_GET, &cells, 1, &t));
    uint64_t range = t->cells[0].as.object;
    dna_free(t);
    must(dna_member(book, range, "Font", DNA_GET, NULL, 0, &t));
    uint64_t font = t->cells[0].as.object;
    dna_free(t);
    must(dna_member(book, font, "Bold", DNA_PUT, &yes, 1, NULL));

    must(dna_book_save(book, "loan.xlsx"));
    dna_engine_free(engine);
    puts("saved loan.xlsx");
    return 0;
}
