# DNA Calc for C

Three headers and three libraries, each inside the next. A program needs one of them.
[What holds in every language](README.md) is on its own page. The headers say what each call does and are the contract for every
binding.

Download the package for your system from the [Releases page](https://github.com/DnaCalc/DnaCalc/releases):

```sh
tar xzf dnacalc-libraries-*-linux-x64.tar.gz
cd dnacalc-libraries-*-linux-x64/
export PKG_CONFIG_PATH=$PWD/lib/pkgconfig LD_LIBRARY_PATH=$PWD/lib
cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan
```

The last line needs a folder without spaces in its whole path, because the shell splits what `pkg-config` answers. In another folder,
write `-Iinclude -Llib -ldnacalc` in its place.

On Windows the libraries are in `bin`, and `lib` has the import libraries for the GNU linker. The calls are `stdcall` in the 32-bit
build; the headers declare that.

## The rules

- **Every call answers a status,** `DNA_OK` or why not, and gives its result through the last argument. `dna_last_error` has
  the words. `DNA_OK` says that the call was made, and not that the answer is a number: a cell can have an error or a text. So look
  at the `kind` of a value before you read its `number`.
- **Text is UTF-16,** `u"like this"` in C11. `dna_from_utf8` and `dna_to_utf8` convert.
- **What you give stays yours,** and must be there until the call ends.
- **What you get is a table,** one cell or many, row by row. Give it back with `dna_free`.
- **An engine stays on its thread,** and `dna_engine_free` frees everything that belongs to it: its workbooks and formulas
  too. A pointer to one that is freed must not be used again; the library cannot tell.
- **`dna_settings` can grow.** Set its `size` to `sizeof(dna_settings)` and what you do not use to zero.

## A function

```c
#include <dnacalc_functions.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    const dna_table *answer;
    dna_settings settings = {.size = sizeof settings, .locale = u"en-US", .processor = DNA_PROCESSOR_AMD};
    if (dna_engine_new(&settings, &engine) != DNA_OK) return 1;

    dna_value given[] = {dna_number(0.0925 / 12), dna_number(240), dna_number(-250000)};
    if (dna_call(engine, u"PMT", given, 3, &answer) == DNA_OK) {
        const dna_value *payment = answer->cells;
        if (payment->kind == DNA_NUMBER) printf("%.2f\n", payment->as.number);
        else if (payment->kind == DNA_ERROR) printf("Excel's error %d\n", (int)payment->as.integer); /* 2036 is #NUM! */
        dna_free(answer);
    }
    dna_engine_free(engine);
    return 0;
}
```

```text
2289.67
```

## A workbook

```c
#include <dnacalc.h>
#include <stdio.h>

int main(void) {
    dna_engine *engine;
    dna_workbook *book;
    const dna_table *answer;
    if (dna_engine_new(NULL, &engine) != DNA_OK || dna_workbook_new(engine, &book) != DNA_OK) return 1;

    dna_value numbers[] = {dna_number(1), dna_number(2), dna_number(3)};
    dna_set(book, u"A1:A3", numbers, 3);         /* values, untouched */
    dna_enter(book, u"B1", u"=SUM(A1:A3)/0");    /* as a person types it */
    dna_enter(book, u"B2", u"=SUM(A1:A3)*10");

    if (dna_get(book, u"B1:B2", &answer) == DNA_OK) {
        for (const dna_value *cell = answer->cells; cell < answer->cells + answer->rows * answer->columns; cell++)
            if (cell->kind == DNA_ERROR) printf("Excel's error %d\n", (int)cell->as.integer);
            else if (cell->kind == DNA_NUMBER) printf("%g\n", cell->as.number);
        dna_free(answer);
    }
    if (dna_get(book, u"NoSuchSheet!A1", &answer) != DNA_OK) {
        char words[300];
        const dna_char *why = dna_last_error(engine);
        dna_to_utf8(why, dna_length(why), words, sizeof words, NULL);
        printf("refused: %s\n", words);
    }
    dna_engine_free(engine);
    return 0;
}
```

```text
Excel's error 2007
60
refused: "NoSuchSheet!A1" names no cells of this workbook
```

## More

The package has three samples in `examples`: `mortgage.c` calls functions with arrays, `explain.c` looks into a formula, and `loan.c`
has a workbook, a function of the program's own, the steps of a cell and Excel's object model.

The function of `loan.c` lives in the program, not in the file. A program that opens the saved workbook without it, DNA Calc and
Excel among them, calculates `#NAME?` for its cells. So does every wrapper's function.

`dna_set` with `count` values does not know their rows and columns. Give it one value, a `dna_array`, to have the library check that
they are those of the address.

A binding for another language needs only the headers. Three things to know: the callback of `dna_define` runs on the engine's
thread and may call nothing of the library but `dna_convert`, which reads an argument as Excel would, and `dna_answer`; the text of `dna_last_error` holds until the next call
on the engine; and `dna_version` answers 1 until something changes that a compiled program would notice.
