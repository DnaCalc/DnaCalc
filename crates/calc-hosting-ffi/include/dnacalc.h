/* DNA Calc as a C library: workbooks, calculation and Excel's object model. TRIAL VERSION: names and layouts can
 * still change.
 *
 * It has all of dnacalc_formulas.h, and so all of dnacalc_functions.h: a program needs one of the three libraries.
 * An engine here is one application: its settings, its functions and its open workbooks. */
#ifndef DNACALC_H
#define DNACALC_H
#include "dnacalc_formulas.h"
#ifdef __cplusplus
extern "C" {
#endif

typedef struct dna_book dna_book;

enum { /* dna_value.state, of a cell that was read */
    DNA_ENTERED = 0,       /* a constant, or an empty cell */
    DNA_CALCULATED = 1,    /* DNA Calc worked it out from the present cells */
    DNA_FROM_FILE = 2,     /* the file's own saved result; nothing was calculated */
    DNA_OUT_OF_DATE = 3,   /* waits for a calculation */
    DNA_UNSUPPORTED = 4    /* the formula uses something DNA Calc cannot do yet; it has no value */
};

/* What a workbook may do. Both calls come before the engine's first workbook. */
enum { DNA_MACROS_OFF = 0, DNA_MACROS_GUARDED = 1, DNA_MACROS_UNGUARDED = 2 };
int32_t DNA_API dna_allow_macros(dna_engine *engine, uint32_t level); /* without it, VBA does not run */
/* Read a file for a macro. Without it DNA Calc uses no files but those the program names. The callback hands the
 * bytes over with dna_give_file and answers 0. */
typedef int32_t (DNA_API *dna_reader)(void *user, const char *path, void *sink);
int32_t DNA_API dna_read_files_with(dna_engine *engine, dna_reader reader, void *user);
void DNA_API dna_give_file(void *sink, const void *bytes, size_t length);

/* Workbooks. Any format DNA Calc reads: .xlsx, .xlsm, .xlsb, .xls, ... */
int32_t DNA_API dna_book_new(dna_engine *engine, dna_book **book);
int32_t DNA_API dna_book_open(dna_engine *engine, const char *path, dna_book **book);
int32_t DNA_API dna_book_open_bytes(dna_engine *engine, const char *name, const void *bytes, size_t length, dna_book **book);
int32_t DNA_API dna_book_save(dna_book *book, const char *path);
int32_t DNA_API dna_book_save_bytes(dna_book *book, const uint8_t **bytes, size_t *length); /* until the next save */
void DNA_API dna_book_close(dna_book *book);

/* Cells. An address is what a formula could say: "B2", "Sheet1!A1:C100", "'My sheet'!A:C". */
int32_t DNA_API dna_enter(dna_book *book, const char *address, const char *text);  /* as typed: a formula, a date, a number */
int32_t DNA_API dna_set(dna_book *book, const char *address, const dna_value *cells, uint32_t count); /* values, untouched */
int32_t DNA_API dna_get(dna_book *book, const char *address, const dna_table **answer);
int32_t DNA_API dna_why(dna_book *book, const char *address, const dna_table **answer); /* DNA_UNSUPPORTED: the reason */
int32_t DNA_API dna_calculate(dna_book *book, int32_t everything);

/* The formula in a cell: its text as Excel shows it, and its steps and parts as for a dna_formula. Places count in that
 * text. A formula that calls VBA or the program's functions has no steps yet. */
int32_t DNA_API dna_book_formula(dna_book *book, const char *cell, const dna_table **answer);
int32_t DNA_API dna_book_steps(dna_book *book, const char *cell, const dna_table **answer);
int32_t DNA_API dna_book_part(dna_book *book, const char *cell, uint32_t start, uint32_t length, const dna_table **answer);

/* Excel's object model, all of it that DNA Calc has, by name. Object 0 is Application, with this workbook active.
 * An answer of kind DNA_OBJECT is a new object: give it to dna_release when it is not needed. */
enum { DNA_GET = 0, DNA_PUT = 1, DNA_CALL = 2 };
int32_t DNA_API dna_member(dna_book *book, uint64_t object, const char *member, int32_t how, const dna_value *arguments,
                   uint32_t count, const dna_table **answer);
int32_t DNA_API dna_class(dna_book *book, uint64_t object, const dna_table **answer); /* "Range", "Worksheet", ... */
void DNA_API dna_release(dna_book *book, uint64_t object);

#ifdef __cplusplus
}
#endif
#endif
