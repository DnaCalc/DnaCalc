/* DNA Calc Functions: Excel's worksheet functions as a C library. TRIAL VERSION: names and layouts can still change.
 *
 * An engine holds the settings of its calls. It belongs to the thread that made it; a call from another thread
 * answers DNA_WRONG_THREAD. A process may have many engines, such as one for each thread.
 *
 * All text is UTF-16, in both directions: cells, names, addresses, formulas, file paths and errors, as in Excel, VBA, .NET
 * and JavaScript. Write it as u"text". Its type is dna_char, so a compiler stops or warns at a char * given by mistake.
 * No setting changes this. A length, and a place in a formula, counts dna_chars. Text from a UTF-8 file or for a
 * terminal goes through dna_from_utf8 and dna_to_utf8, which refuse what is not valid and never cut a text short.
 *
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

/* One 16-bit unit of UTF-16. */
#ifdef __cplusplus
typedef char16_t dna_char;
#else
typedef uint16_t dna_char;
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
    DNA_TEXT = 2,          /* UTF-16; dna_text makes one */
    DNA_BOOL = 3,
    DNA_ERROR = 4,         /* integer: Excel's number, 2007 is #DIV/0! */
    DNA_ARRAY = 5,         /* values as in {1,2;3,4}. dna_call puts them in cells for a parameter that takes only cells,
                              as COUNTIF's first does, and when one of them is empty, which only a cell can be. */
    DNA_MISSING = 6,       /* an argument left out, as in PMT(r,n,pv,,1); in cells or an array it is an empty one */
    DNA_INTEGER = 7,       /* DNA_INTEGER to DNA_OBJECT: Excel's object model only, in dnacalc.h */
    DNA_DATE = 8,          /* number: days from 30 December 1899, also where dates count from 1904 */
    DNA_CURRENCY = 9,      /* integer: ten thousandths */
    DNA_OBJECT = 10,
    DNA_RANGE = 11         /* an argument only: values in cells, whatever the parameter */
};

struct dna_table;
typedef struct dna_value { /* 16 bytes */
    uint16_t kind;
    uint16_t state;        /* of a cell of a workbook, see dnacalc.h; otherwise 0 */
    uint32_t length;       /* of text: its dna_chars, without the zero that ends an answer's text */
    union {
        double number;
        int64_t integer;   /* BOOL, ERROR, INTEGER, CURRENCY */
        const dna_char *text;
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
    uint32_t size;         /* sizeof(dna_settings). Later versions add fields at the end. A library takes an older,
                            * shorter struct, and a longer one if the fields it does not know are zero; otherwise
                            * the answer is DNA_REFUSED. */
    uint32_t date_1904;    /* dates count from 1904; a workbook has a setting of its own */
    const dna_char *locale; /* u"en-US" */
    double now;            /* a fixed date and time for NOW and TODAY, as an Excel serial number that counts from
                            * 1900, also where date_1904 is on or a workbook counts from 1904 */
    uint64_t seed;         /* a fixed start for RAND */
    uint32_t processor;    /* one of DNA_PROCESSOR_ */
    uint32_t excel_version; /* the version of Excel whose answers it gives, by Microsoft's name for it: 2611. 0 is the
                            * newest the library knows. DNA_REFUSED for a version it does not know. */
} dna_settings;

/* Excel's logarithms, powers, exponentials and trigonometry use four instructions that Intel's and AMD's processors
 * answer differently, mostly in the last bit. This chooses whose bits an engine gives, in its functions, formulas and
 * workbooks. Values read from a file stand until they are recalculated, and the file does not remember the choice. */
enum {
    DNA_PROCESSOR_DEFAULT = 0, /* THIS where there is one, as Excel does; otherwise INTEL on a Mac and AMD elsewhere */
    DNA_PROCESSOR_THIS = 1,    /* the processor of this machine; DNA_REFUSED where the library cannot use it */
    DNA_PROCESSOR_INTEL = 2,   /* a model of Intel's in software, the same bits on every machine; very close, not exact */
    DNA_PROCESSOR_AMD = 3      /* a model of AMD's in software, the same bits on every machine */
};

uint32_t DNA_API dna_version(void); /* 1 */
int32_t DNA_API dna_engine_new(const dna_settings *settings, dna_engine **engine);
int32_t DNA_API dna_engine_free(dna_engine *engine); /* and all that belongs to it; do not use a pointer to any of it again.
    On its own thread, and not from a function that a calculation calls: there it frees nothing and does not answer DNA_OK. */
uint32_t DNA_API dna_processor(const dna_engine *engine); /* which one is in use: THIS, INTEL or AMD */
uint32_t DNA_API dna_excel_version(const dna_engine *engine); /* which one is in use, never 0 */
const dna_char *DNA_API dna_last_error(const dna_engine *engine); /* valid until the next call on the engine */
void DNA_API dna_free(const dna_table *answer);

/* Call a worksheet function by its name. The answer is a table of one cell, or of the shape of an array answer.
 * Arrays work as in a formula: PMT with an array of rates answers an array of payments. There is no formula and no
 * sheet: LET, LAMBDA and its helpers, INDIRECT, SHEET, and ROW without an argument need dnacalc_formulas.h, and
 * functions of a program are defined and used there too. */
int32_t DNA_API dna_call(dna_engine *engine, const dna_char *function, const dna_value *arguments, uint32_t count,
                 const dna_table **answer);

/* Every worksheet function, one in each row: name, signature, description, fewest and most arguments,
 * whether it is volatile, whether DNA Calc can calculate it. */
int32_t DNA_API dna_functions(dna_engine *engine, const dna_table **answer);
/* The parameters of one function, one in each row: name, whether it is optional, whether it repeats,
 * whether it takes only cells. */
int32_t DNA_API dna_parameters(dna_engine *engine, const dna_char *function, const dna_table **answer);

/* UTF-8 to UTF-16 and back. `to` has room for `room` units (or bytes), the zero at the end included, and `length`, which
 * may be NULL, gets the length without the zero. Too little room: DNA_BAD_ARGUMENT, with the length it needs and an empty
 * text in `to`. Text that is not valid: DNA_REFUSED. With room 0 they only tell the length. Enough room always:
 * strlen(from) + 1 units, and 3 * units + 1 bytes. */
int32_t DNA_API dna_from_utf8(const char *from, dna_char *to, size_t room, size_t *length);
int32_t DNA_API dna_to_utf8(const dna_char *from, size_t units, char *to, size_t room, size_t *length);
size_t DNA_API dna_length(const dna_char *text); /* the dna_chars before the zero */
/* For VBA, which reads no memory at an address: moves size bytes. */
void DNA_API dna_copy(void *to, const void *from, size_t size);

/* Values to give to a call. Text and tables are not copied: they stay yours, and must be there until the call ends. */
static inline dna_value dna_empty(void) { dna_value v; v.kind = DNA_EMPTY; v.state = 0; v.length = 0; v.as.object = 0; return v; }
static inline dna_value dna_number(double x) { dna_value v = dna_empty(); v.kind = DNA_NUMBER; v.as.number = x; return v; }
static inline dna_value dna_bool(int x) { dna_value v = dna_empty(); v.kind = DNA_BOOL; v.as.integer = x != 0; return v; }
static inline dna_value dna_text(const dna_char *x) {
    dna_value v = dna_empty(); v.kind = DNA_TEXT; v.length = (uint32_t)dna_length(x); v.as.text = x; return v;
}
static inline dna_value dna_array(const dna_table *x) { dna_value v = dna_empty(); v.kind = DNA_ARRAY; v.as.array = x; return v; }
static inline dna_value dna_range(const dna_table *x) { dna_value v = dna_array(x); v.kind = DNA_RANGE; return v; }
static inline dna_value dna_missing(void) { dna_value v = dna_empty(); v.kind = DNA_MISSING; return v; }

#ifdef __cplusplus
}
#endif
#endif
