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

typedef struct dna_workbook dna_workbook;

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
typedef int32_t (DNA_API *dna_reader)(void *user, const dna_char *path, void *sink);
int32_t DNA_API dna_read_files_with(dna_engine *engine, dna_reader reader, void *user);
void DNA_API dna_give_file(void *sink, const void *bytes, size_t length);

/* Workbooks. Any format DNA Calc reads: .xlsx, .xlsm, .xlsb, .xls, ... */
int32_t DNA_API dna_workbook_new(dna_engine *engine, dna_workbook **book);
int32_t DNA_API dna_workbook_open(dna_engine *engine, const dna_char *path, dna_workbook **book);
int32_t DNA_API dna_workbook_open_bytes(dna_engine *engine, const dna_char *name, const void *bytes, size_t length, dna_workbook **book);
/* As this file, which is the workbook's file from then on, as after Excel's Save As. The ending of the name decides the format. */
int32_t DNA_API dna_workbook_save(dna_workbook *book, const dna_char *path);
int32_t DNA_API dna_workbook_save_bytes(dna_workbook *book, const uint8_t **bytes, size_t *length); /* until the next save */
/* Without saving. The pointer must not be used again. dna_engine_free also closes the workbooks that are left. A function of
   your own that this workbook's calculation calls cannot close it: the workbook stays open, and the answer is not DNA_OK. The
   same goes for another thread than the engine's. */
int32_t DNA_API dna_workbook_close(dna_workbook *book);

/* Cells. An address is what a formula could say: "B2", "Sheet1!A1:C100", "'My sheet'!A:C".
 * One without a sheet is on the active sheet, as for Application.Range. */
int32_t DNA_API dna_enter(dna_workbook *book, const dna_char *address, const dna_char *text);  /* as typed: a formula, a date, a number.
    In several cells it goes in each, and a formula's relative references go along, as with Ctrl+Enter. */
/* Values, untouched: as many as the address has cells, row by row; or one dna_array, whose rows and columns must be those of the address. */
int32_t DNA_API dna_set(dna_workbook *book, const dna_char *address, const dna_value *cells, uint32_t count);
int32_t DNA_API dna_get(dna_workbook *book, const dna_char *address, const dna_table **answer);
int32_t DNA_API dna_why(dna_workbook *book, const dna_char *address, const dna_table **answer); /* DNA_UNSUPPORTED: the reason */
int32_t DNA_API dna_calculate(dna_workbook *book, int32_t everything);

/* The formula in a cell: its text as Excel shows it, and its steps and parts as for a dna_formula. Places count in that
 * text. A formula that calls VBA or the program's functions has no steps yet. */
int32_t DNA_API dna_workbook_formula(dna_workbook *book, const dna_char *cell, const dna_table **answer);
int32_t DNA_API dna_workbook_steps(dna_workbook *book, const dna_char *cell, const dna_table **answer);
int32_t DNA_API dna_workbook_part(dna_workbook *book, const dna_char *cell, uint32_t start, uint32_t length, const dna_table **answer);

/* Excel's object model, all of it that DNA Calc has, by name. Object 0 is Application, and a call on it first
 * makes this workbook active. To keep to a workbook that Activate made active, ask object 0 once for its member "Application"
 * and use that object. An answer of kind DNA_OBJECT is a new object, which any open workbook of the engine takes, also when the
 * one that gave it is closed. Give it to dna_release when it is not needed. An object of another engine is refused. */
enum { DNA_GET = 0, DNA_PUT = 1, DNA_CALL = 2 };
int32_t DNA_API dna_member(dna_workbook *book, uint64_t object, const dna_char *member, int32_t how, const dna_value *arguments,
                   uint32_t count, const dna_table **answer);
int32_t DNA_API dna_class(dna_workbook *book, uint64_t object, const dna_table **answer); /* "Range", "Worksheet", ... */
void DNA_API dna_release(dna_workbook *book, uint64_t object);

#ifdef __cplusplus
}
#endif
#endif
