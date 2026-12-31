#include <dnacalc.h>
#include <stdio.h>
#include <stdlib.h>

static void ok(int status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc status %d\n", status);
        exit(1);
    }
}

static void DNA_API rate_for(void *data, dna_call_context *call,
                             const dna_value *args, uint32_t count) {
    if (count != 1 || args[0].kind != DNA_NUMBER) return;
    dna_value rate = dna_number(args[0].as.number >= 700 ? 0.0925 : 0.115);
    dna_answer(call, &rate);
}

static uint64_t property(dna_workbook *book, uint64_t parent, const dna_char *name, dna_value *arg) {
    const dna_table *t;
    ok(dna_member(book, parent, name, DNA_GET, arg, arg ? 1 : 0, &t));
    if (t->cells[0].kind != DNA_OBJECT) exit(2);
    uint64_t id = t->cells[0].as.object;
    dna_free(t);
    return id;
}

static void check(const dna_char *file, const dna_char *output) {
    dna_engine *engine;
    dna_workbook *book;
    ok(dna_engine_new(NULL, &engine));
    ok(dna_define(engine, u"RATE_FOR", rate_for, NULL));
    ok(dna_workbook_open(engine, file, &book));
    ok(dna_calculate(book, 1));
    dna_value decisions[4] = {dna_text(u"Decision")};
    for (int i = 1; i <= 3; i++) {
        dna_char cell[] = {'B', '1' + i, 0};
        dna_value address = dna_text(cell);
        uint64_t range = property(book, 0, u"Range", &address);
        uint64_t format = property(book, range, u"DisplayFormat", NULL);
        uint64_t fill = property(book, format, u"Interior", NULL);
        const dna_table *t;
        ok(dna_member(book, fill, u"Color", DNA_GET, NULL, 0, &t));
        dna_value v = t->cells[0];
        if (v.kind != DNA_INTEGER && v.kind != DNA_NUMBER) exit(3);
        int red = (v.kind == DNA_INTEGER ? v.as.integer : v.as.number) == 255;
        printf("%s ", red ? "HOLD" : "SEND");
        decisions[i] = dna_text(red ? u"HOLD" : u"SEND");
        dna_free(t);
        dna_release(book, fill);
        dna_release(book, format);
        dna_release(book, range);
    }
    puts("");
    ok(dna_set(book, u"G1:G4", decisions, 4));
    ok(dna_workbook_save(book, output));
    dna_engine_free(engine);
}

int main(void) {
    check(u"direct.xlsx", u"c-direct.xlsx");
    check(u"fallback.xlsx", u"c-fallback.xlsx");
    check(u"cell.xlsx", u"c-cell.xlsx");
    check(u"plain.xlsx", u"c-plain.xlsx");
}
