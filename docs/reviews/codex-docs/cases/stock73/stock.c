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

static uint64_t rule_at(const dna_char *address) {
    dna_value cells = dna_text(address);
    dna_value index = dna_number(1);
    uint64_t range = get_object(0, u"Range", &cells);
    uint64_t rules = get_object(range, u"FormatConditions", NULL);
    uint64_t rule = get_object(rules, u"Item", &index);
    dna_release(book, rules);
    dna_release(book, range);
    return rule;
}

static void trial(int refresh, int reverse, const dna_char *name) {
    dna_engine *engine;
    check(dna_engine_new(NULL, &engine));
    check(dna_workbook_open(engine, u"order.xlsx", &book));
    uint64_t large = rule_at(u"B2:B4");
    uint64_t low = rule_at(u"C2:C4");
    assert(large != low);
    check(dna_member(book, reverse ? low : large, u"Delete", DNA_CALL, NULL, 0, NULL));
    if (refresh) {
        dna_release(book, low);
        low = rule_at(u"C2:C4");
    }
    check(dna_member(book, reverse ? large : low, u"Delete", DNA_CALL, NULL, 0, NULL));
    check(dna_calculate(book, 1));
    check(dna_workbook_save(book, name));
    dna_release(book, low);
    dna_release(book, large);
    dna_engine_free(engine);
}

int main(void) {
    trial(0, 0, u"c-kept.xlsx");
    trial(1, 0, u"c-again.xlsx");
    trial(0, 1, u"c-reverse.xlsx");
    return 0;
}
