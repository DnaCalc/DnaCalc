# Help for functions while a formula is typed

Govert, 25 December 2026: turn off the Excel-DNA IntelliSense display inside DNA Calc, find the descriptions where it finds
them, and show them in the Function Explorer and in every formula field, alike for built-in and other functions, with links
to more help.

## What a person sees

While a call is typed, one card stands below the text: the signature with the current argument marked, what the function
does, what the current argument is for, and a link. A built-in function's link opens its page of the Excel Functions
Handbook. Another function's link is the one its author gave. The list of names under a formula has the other functions
too, each with its description and where it comes from. The same card is in a cell, the formula bar, the Formula Explorer
and Notebook. Insert Function lists the functions under their own categories.

There is one card in the page for each field, `popover="manual"` in the top layer, and it is drawn only while its field has
the focus and a draft (`apps/dna-formula-ui/src/function_card.rs`). It goes when the formula is entered or left, when the
field loses the focus and when the field itself goes, because it is part of the field. It never covers the text being typed.

## Where descriptions come from

The later line wins, argument by argument. A description that a source leaves out stays as an earlier one gave it.

| Kind of function | Sources |
|---|---|
| XLL | `xlfRegister`: names of the arguments, category, help topic, description, a description of each argument. Then what the add-in says when asked (below). Then the file `<name>.IntelliSense.xml` beside the `.xll`. |
| VBA in an `.xlam` or `.xla` | The code itself: names, `Optional`, `ParamArray`. Then the file `<name>.IntelliSense.xml` beside the add-in, `Application.MacroOptions`, the custom XML part, the `_IntelliSense_` worksheet. |
| VBA in the workbook | The same, with the file beside the workbook. |
| JavaScript (Office add-in) | The add-in's own metadata. |
| Name that holds a LAMBDA | The LAMBDA's arguments, `[x]` for an optional one, and the comment of the name. |

**Asking the add-in.** Excel-DNA and xlOil register a hidden function, `RegistrationInfo_` and a GUID, that
ExcelDna.IntelliSense calls for the descriptions; any other add-in can do the same. DNA Calc calls it with the version of the
last answer, -1 at first, each time it collects the functions: after a load, and after the add-in registers something more.
The answer is an array with the path and the version in its first row. Each later row that begins with an empty cell has the
arguments of `xlfRegister` in their order: the name in column 3 (from 0), the argument names in 4, the help topic in 8,
the description in 9, and the arguments' descriptions from 10. Any other answer means that nothing is new.

- xlOil tells of each function once, so what an add-in said stays until it is unloaded.
- An add-in describes only the functions that are its own now, not one of that name that another add-in registered later.
- A help topic counts when it is a web address or has a `!`; xlOil gives the category there.
- It runs the add-in's code, so it happens only where that may run. A failure costs only the descriptions.
- DNA Calc offers no `IntelliSenseServerControl_...` function. An add-in that changes only its texts, and registers nothing,
  is heard when the functions are next collected.

Formats, as [ExcelDna.IntelliSense](https://github.com/Excel-DNA/IntelliSense/wiki) defines them:

- **XML**, namespace `http://schemas.excel-dna.net/intellisense/1.0`: `IntelliSense/FunctionInfo/Function` with `Name`,
  `Description`, `HelpTopic`, and `Argument` with `Name` and `Description`.
- **Worksheet** `_IntelliSense_`, hidden or not: `FunctionInfo` in A1 and the version in B1; from row 2 the function, its
  description, its help topic, then an argument and its description, and so on.

An argument named `[x]` is optional, and one that ends in `...` repeats. `!0` after a web address in a help topic is
Excel's own habit and is left out.

Not read: `<name>.dna` resources and an XML file packed inside an `.xll`; Excel-DNA registers what its attributes say, so
those descriptions arrive by `xlfRegister`. A page in a browser has no files beside a workbook, so there a workbook's own
sheet or custom XML counts.

## Turning the Excel-DNA display off

ExcelDna.IntelliSense follows Excel's own windows through UI Automation. In DNA Calc it has nothing to follow, and two
displays would fight. `calc_addin_host::prepare_process` sets `EXCELDNA_INTELLISENSE_DISABLEDVERSIONS` to `*` before any
add-in loads, as the display's own documentation has it for switching itself off. The add-in works as before; only its
display does not start. A value that a person set is kept. A program that DNA Calc starts inherits the variable, so an
Excel started by a macro of DNA Calc has the display off too.

## In the code

| Part | Place |
|---|---|
| Reading XML, rows and an add-in's answer | `crates/calc-xll-values/src/function_info.rs` |
| Laying descriptions over registered functions | `CallableTable::document`, `crates/calc-fml/src/callable.rs` |
| XLL: asking it, and the file beside it | `crates/calc-addin-host/src/host.rs`; in a page `crates/calc-xll-page/src/host.rs` |
| VBA add-ins | `crates/calc-host-vba/src/addins.rs` |
| A workbook's own functions | `crates/calc-host/src/function_docs.rs` |
| What a view gets | `WorkbookQuery::Functions`, `crates/calc-skin/src/functions.rs` (contract 1.88) |
| Texts for built-in arguments | `crates/calc-catalogue/data/argument-help.tsv`, written in our own words |
| Card and list | `apps/dna-formula-ui/src/function_card.rs`, `formula_field.rs` |
