/* DNA Calc Functions: Excel's worksheet functions as a C library. TRIAL VERSION: names and layouts can still change.
 *
 * An engine holds the settings of its calls. It belongs to the thread that made it; a call from another thread
 * answers DNA_WRONG_THREAD. A process may have many engines, such as one for each thread.
 * DNA Calc holds text as Excel, VBA and .NET do, in UTF-16. A value gives or takes it in that form (DNA_TEXT16, no
 * conversion) or in UTF-8 (DNA_TEXT); both keep every text Excel can hold, half a character pair too. The engine's
 * settings choose the form of its answers. Names, addresses and formulas are given to the library as UTF-8.
 * All answers of type dna_table are freed with dna_free.
 *
 * dnacalc_formulas.h has all of this and formulas; dnacalc.h has all of that and workbooks. */
#ifndef DNACALC_FUNCTIONS_H
#define DNACALC_FUNCTIONS_H
#include <stddef.h>
#include <stdint.h>
/* 32-bit Windows programs call the library, and it calls them, by stdcall, the convention of Windows and of VBA's
 * Declare. Everywhere else a processor has one convention and this says nothing. */
#if defined(_WIN32) && !defined(_WIN64)
#define DNA_API __stdcall
#else
#define DNA_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct dna_engine dna_engine;

/* How a call of the library ended. An Excel error such as #DIV/0! is a value, not one of these. */
enum {
    DNA_OK = 0,
    DNA_BAD_ARGUMENT = 1,  /* the call itself is wrong: a null pointer, an address that names no cells */
    DNA_REFUSED = 2,       /* Excel's rules refuse it, or a file cannot be read; dna_last_error says why */
    DNA_NOT_MODELLED = 3,  /* Excel can do this, and DNA Calc or this library cannot */
    DNA_WRONG_THREAD = 4,
    DNA_FAILED = 5         /* a fault in the library */
};

enum { /* dna_value.kind */
    DNA_EMPTY = 0,         /* an empty cell */
    DNA_NUMBER = 1,
    DNA_TEXT = 2,          /* UTF-8 */
    DNA_BOOL = 3,
    DNA_ERROR = 4,         /* integer: Excel's number, 2007 is #DIV/0! */
    DNA_ARRAY = 5,         /* values as in {1,2;3,4}. dna_call puts them in cells for a parameter that takes only cells,
                              as COUNTIF's first does, and when one of them is empty, which only a cell can be. */
    DNA_MISSING = 6,       /* an argument left out, as in PMT(r,n,pv,,1) */
    DNA_INTEGER = 7,       /* DNA_INTEGER to DNA_OBJECT: Excel's object model only, in dnacalc.h */
    DNA_DATE = 8,
    DNA_CURRENCY = 9,      /* integer: ten thousandths */
    DNA_OBJECT = 10,
    DNA_RANGE = 11,        /* an argument only: values in cells, whatever the parameter */
    DNA_TEXT16 = 12        /* text as UTF-16 */
};

struct dna_table;
typedef struct dna_value { /* 16 bytes */
    uint16_t kind;
    uint16_t state;        /* of a cell of a workbook, see dnacalc.h; otherwise 0 */
    uint32_t length;       /* of text: bytes of UTF-8, or 16-bit units of UTF-16 */
    union {
        double number;
        int64_t integer;   /* BOOL, ERROR, INTEGER, CURRENCY */
        const char *text;
        const uint16_t *text16;
        const struct dna_table *array; /* ARRAY and RANGE */
        uint64_t object;
    } as;
} dna_value;

typedef struct dna_table { /* row by row */
    uint32_t rows, columns;
    const dna_value *cells;
} dna_table;

/* Zero in a field means the default. */
typedef struct dna_settings {
    uint32_t size;         /* sizeof(dna_settings), so that later versions can add fields */
    uint32_t date_1904;    /* dates count from 1904; a workbook has a setting of its own */
    const char *locale;    /* "en-US" */
    double now;            /* a fixed date and time for NOW and TODAY, as an Excel serial number */
    uint64_t seed;         /* a fixed start for RAND */
    uint32_t utf16;        /* 1: answers have DNA_TEXT16, and a place in a formula counts 16-bit units, as .NET does */
} dna_settings;

uint32_t DNA_API dna_version(void); /* 1 */
int32_t DNA_API dna_engine_new(const dna_settings *settings, dna_engine **engine);
void DNA_API dna_engine_free(dna_engine *engine);
const char *DNA_API dna_last_error(const dna_engine *engine); /* valid until the next call on the engine */
void DNA_API dna_free(const dna_table *answer);

/* Call a worksheet function by its name. The answer is a table of one cell, or of the shape of an array answer.
 * Arrays work as in a formula: PMT with an array of rates answers an array of payments. There is no formula and no
 * sheet: LET, LAMBDA and its helpers, INDIRECT, SHEET, and ROW without an argument need dnacalc_formulas.h, and
 * functions of a program are defined and used there too. */
int32_t DNA_API dna_call(dna_engine *engine, const char *function, const dna_value *arguments, uint32_t count,
                 const dna_table **answer);

/* Every worksheet function, one in each row: name, signature, description, fewest and most arguments,
 * whether it is volatile, whether DNA Calc can calculate it. */
int32_t DNA_API dna_functions(dna_engine *engine, const dna_table **answer);
/* The parameters of one function, one in each row: name, whether it is optional, whether it repeats,
 * whether it takes only cells. */
int32_t DNA_API dna_parameters(dna_engine *engine, const char *function, const dna_table **answer);

/* For VBA, which reads no memory at an address. dna_copy moves size bytes; dna_copy_error gives the error in UTF-16. */
void DNA_API dna_copy(void *to, const void *from, size_t size);
uint32_t DNA_API dna_copy_error(const dna_engine *engine, uint16_t *text, uint32_t size); /* its whole length */

#ifdef __cplusplus
}
#endif
#endif
