/* DNA Calc Formulas: one Excel formula, its value, its steps and help for writing it. This is what DNA Calc - Formula
 * Explorer works with. TRIAL VERSION: names and layouts can still change.
 *
 * It has all of dnacalc_functions.h. A place in a formula is counted from 0, with the "=", in bytes of its UTF-8 text, or
 * in 16-bit units with the setting utf16. */
#ifndef DNACALC_FORMULAS_H
#define DNACALC_FORMULAS_H
#include "dnacalc_functions.h"
#ifdef __cplusplus
extern "C" {
#endif

typedef struct dna_formula dna_formula;
typedef struct dna_call_context dna_call_context;

/* A formula with the cells and names it uses. It stands in the last cell of Sheet1, out of the way, and all other
 * cells are empty. */
int32_t DNA_API dna_formula_new(dna_engine *engine, const char *text, dna_formula **formula);
void DNA_API dna_formula_free(dna_formula *formula); /* dna_engine_free also frees the formulas that are left */
int32_t DNA_API dna_formula_text(dna_formula *formula, const char *text);     /* another text over the same cells */
int32_t DNA_API dna_formula_place(dna_formula *formula, const char *address); /* the cell it stands in, for ROW() and @ */
int32_t DNA_API dna_formula_set(dna_formula *formula, const char *address, const dna_value *cells, uint32_t count);
int32_t DNA_API dna_formula_name(dna_formula *formula, const char *name, const char *text); /* "Rate", "=Rates!$B$2" */

/* The value. A text that is not a formula answers DNA_REFUSED; dna_formula_problems says where. */
int32_t DNA_API dna_formula_value(dna_formula *formula, const dna_table **answer);
/* The value as cells show it with a number format such as "0.00%" or "d mmm yyyy"; all texts. */
int32_t DNA_API dna_formula_shown(dna_formula *formula, const char *format, const dna_table **answer);
/* What stops the formula, one in each row: start, length, message. No rows: it has a value. */
int32_t DNA_API dna_formula_problems(dna_formula *formula, const dna_table **answer);
/* Each part of the formula with the value it gave in one calculation, in the order of the work: start, length, depth,
 * value. A part that was not needed, such as the branch IF did not take, has the value DNA_MISSING. */
int32_t DNA_API dna_formula_steps(dna_formula *formula, const dna_table **answer);
/* The value of one part by itself, as F9 gives it in Excel's formula bar. */
int32_t DNA_API dna_formula_part(dna_formula *formula, uint32_t start, uint32_t length, const dna_table **answer);
/* The cells the calculation read, one area in each row: "Sheet1!B1:B3". */
int32_t DNA_API dna_formula_reads(dna_formula *formula, const dna_table **answer);

/* Help for an editor. These need the text only. A caret is a place in the text. */
/* What the name at the caret can become: label, kind ("function", "local name", ...), description, and the start and
 * length of the text it replaces. No rows: nothing to complete. */
int32_t DNA_API dna_complete(dna_engine *engine, const char *text, uint32_t caret, const dna_table **answer);
/* The call around the caret: name, signature, description, the argument at the caret from 0. No rows: no call. */
int32_t DNA_API dna_call_at(dna_engine *engine, const char *text, uint32_t caret, const dna_table **answer);
/* The text in pieces for colouring: start, length, role ("function", "name", "number", "text", "operator", ...). */
int32_t DNA_API dna_highlight(dna_engine *engine, const char *text, const dna_table **answer);

/* A worksheet function of the program's own. The callback runs on the engine's thread while it calculates. It must
 * not call the engine, except dna_answer, which copies the value. A call that answers nothing gives #VALUE!. */
typedef void (DNA_API *dna_function)(void *user, dna_call_context *call, const dna_value *arguments, uint32_t count);
int32_t DNA_API dna_define(dna_engine *engine, const char *name, dna_function function, void *user);
void DNA_API dna_answer(dna_call_context *call, const dna_value *value);

#ifdef __cplusplus
}
#endif
#endif
