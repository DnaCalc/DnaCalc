/* A loan calculation: a workbook as the model, a function of ours in it, and the object model for its looks.
 * cc loan.c -I<the three include folders> -L<folder of the library> -ldnacalc */
#include <dnacalc.h>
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

static double amount(const dna_value *cell) { /* DNA_OK says that the call worked; the cell can still have an error or a text */
    if (cell->kind != DNA_NUMBER) {
        if (cell->kind == DNA_ERROR) fprintf(stderr, "there is no amount: Excel's error %d\n", (int)cell->as.integer);
        else fprintf(stderr, "there is no amount: the cell has a value of kind %d\n", cell->kind);
        exit(1);
    }
    return cell->as.number;
}

/* =RATE_FOR(score): our own function, as a cell uses it */
static void DNA_API rate_for(void *user, dna_call_context *call, const dna_value *arguments, uint32_t count) {
    const double *table = user;
    if (count != 1 || arguments[0].kind != DNA_NUMBER) return; /* #VALUE! */
    dna_value rate = dna_number(table[arguments[0].as.number >= 700]);
    dna_answer(call, &rate);
}

int main(void) {
    static const double rates[] = {0.115, 0.0925};
    dna_workbook *book;
    const dna_table *t;

    must(dna_engine_new(NULL, &engine));
    must(dna_define(engine, u"RATE_FOR", rate_for, (void *)rates));
    must(dna_workbook_new(engine, &book));

    dna_value given[] = {dna_text(u"Amount"), dna_number(250000), dna_text(u"Months"), dna_number(240), dna_text(u"Score"), dna_number(712)};
    must(dna_set(book, u"A1:B3", given, 6));
    must(dna_enter(book, u"A4", u"Payment"));
    must(dna_enter(book, u"B4", u"=PMT(RATE_FOR(B3)/12, B2, -B1)"));
    must(dna_get(book, u"B4", &t));
    printf("payment at 712: %.2f\n", amount(t->cells));
    dna_free(t);

    dna_value score = dna_number(640);
    must(dna_set(book, u"B3", &score, 1));
    must(dna_get(book, u"B4", &t));
    printf("payment at 640: %.2f\n", amount(t->cells));
    dna_free(t);

    /* How a cell's formula came to its value: start, length, depth and value of each part. */
    const dna_char *profit = u"=B4*B2-B1";
    must(dna_enter(book, u"B5", profit));
    must(dna_workbook_steps(book, u"B5", &t));
    for (const dna_value *step = t->cells; step < t->cells + 4 * t->rows; step += 4) {
        printf("  "), say(stdout, profit + (int)step[0].as.number, (size_t)step[1].as.number);
        printf(" = %.2f\n", amount(&step[3]));
    }
    dna_free(t);

    /* Range("A1:A4").Font.Bold = True, as in VBA */
    dna_value cells = dna_text(u"A1:A4"), yes = dna_bool(1);
    must(dna_member(book, 0, u"Range", DNA_GET, &cells, 1, &t));
    uint64_t range = t->cells[0].as.object;
    dna_free(t);
    must(dna_member(book, range, u"Font", DNA_GET, NULL, 0, &t));
    uint64_t font = t->cells[0].as.object;
    dna_free(t);
    must(dna_member(book, font, u"Bold", DNA_PUT, &yes, 1, NULL));

    must(dna_workbook_save(book, u"loan.xlsx"));
    dna_engine_free(engine);
    puts("saved loan.xlsx");
    return 0;
}
