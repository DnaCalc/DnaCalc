#include <dnacalc.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static dna_workbook *book;

static void check(int32_t status) {
    if (status != DNA_OK) {
        fprintf(stderr, "DNA Calc status %d\n", status);
        exit(1);
    }
}

static uint64_t get_object(uint64_t parent, const dna_char *name, const dna_value *key) {
    const dna_table *result;
    check(dna_member(book, parent, name, DNA_GET, key, key != NULL, &result));
    assert(result->cells[0].kind == DNA_OBJECT);
    uint64_t id = result->cells[0].as.object;
    dna_free(result);
    return id;
}

static uint64_t cells(const dna_char *address) {
    dna_value key = dna_text(address);
    return get_object(0, u"Range", &key);
}

static void run(const dna_char *source, const dna_char *output, unsigned count) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, source, &book));
    check(dna_calculate(book, 1));
    uint64_t data = cells(u"A1:D5");
    dna_value numbers[] = {dna_number(1), dna_number(2), dna_number(3), dna_number(4)};
    dna_table columns = {count, 1, numbers};
    dna_value args[] = {dna_array(&columns), dna_number(1)};
    check(dna_member(book, data, u"RemoveDuplicates", DNA_CALL, args, 2, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, output));
    dna_release(book, data);
    dna_engine_free(engine);
}

int main(void) {
    run(u"rule.xlsx", u"c-rule-ticket.xlsx", 1);
    run(u"rule.xlsx", u"c-rule-depot.xlsx", 2);
    run(u"rule.xlsx", u"c-rule-all.xlsx", 4);
    run(u"direct.xlsx", u"c-direct-ticket.xlsx", 1);
    run(u"direct.xlsx", u"c-direct-depot.xlsx", 2);
    run(u"direct.xlsx", u"c-direct-all.xlsx", 4);
    run(u"text.xlsx", u"c-text-ticket.xlsx", 1);
    run(u"text.xlsx", u"c-text-depot.xlsx", 2);
    run(u"text.xlsx", u"c-text-all.xlsx", 4);
    return 0;
}
