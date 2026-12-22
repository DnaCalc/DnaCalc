# Census of outside objects in corpus macros

What real macros ask of objects outside Excel, read from the compiled code by `dnacalc portability`
without running a macro (dc-n8rto). `tools/outside-census` holds the two scripts.

The scan covers the 1,799 macro workbooks staged on the Linux machine on 2026-12-22, not the whole
cohort of 3,265 eligible hashes. 79 are locked VBA projects and cannot be read. The rest hold 584
distinct projects, and 580 of them compile far enough to be counted.

| Projects | Windows | Linux |
| --- | ---: | ---: |
| ask for a class outside Excel by name | 17 | 17 |
| of these, every named class and member is supported | 17 (100%) | 12 (71%) |

"Supported" means that DNA Calc has a route for it: on Windows the registered class, which this
Linux scan assumes to be there, and on Linux a portable class. `Scripting.Dictionary` and
`Collection` belong to the VBA engine and are not counted. 397 projects also call members of an
object whose class only a run knows (`x.Select` on an `Object`); the most frequent names, `Select`,
`Value` and `Copy`, are those of Excel's own objects.

## Classes asked for

| Class | Projects | Made with | Sites | In a procedure with an error handler | Linux |
| --- | ---: | --- | ---: | ---: | --- |
| VBScript.RegExp | 6 | CreateObject 4, New 2 | 15 | 3 | portable class |
| Scripting.FileSystemObject | 6 | New 3, CreateObject 3 | 8 | 2 | portable class |
| MSXML2.DOMDocument and .3.0 | 3 | New | 4 | 1 | portable class |
| Word.Application | 2 | CreateObject | 3 | 2 | error 429 |
| Excel.Application | 1 | New | 1 | 0 | error 429 |
| MSForms.DataObject | 1 | New | 1 | 0 | error 429 |
| VBIDE component and code module | 1 | from Excel's VBProject | 3 | 3 | not available |

## Members called on them

All but the two VBIDE properties are late calls. No call passes an array or a named argument.

| Member | Projects | Argument shapes |
| --- | ---: | --- |
| RegExp.Global, Pattern | 4 | value |
| RegExp.IgnoreCase | 2 | value |
| RegExp.Replace | 4 | values, variables, or one of each |
| RegExp.Test, Execute | 3, 2 | a value or a variable |
| Word.Application.Documents | 2 | none |
| Word.Application.ActiveDocument, Selection, Visible, Quit | 1 each | none, or a value |
| FileSystemObject BuildPath, CreateTextFile, FileExists, FolderExists, GetExtensionName, GetFile, GetFolder, OpenTextFile | 1 each | values; OpenTextFile also variables |
| DOMDocument.createElement | 1 | value |

## What stopped projects from compiling

Outside calls stop few projects. Procedures the compiler refused stopped more, and some of those
refusals were DNA Calc's own. Counting the same 584 projects:

| | Before | After |
| --- | ---: | ---: |
| projects with a refused procedure | 45 | 32 |

The repairs: `Count = 1`, `Price = x` and other undeclared names that Excel's `_Global` interface
lacks; `TextBox1 = "x"` in a form's own code; `ThisWorkbook` or a form passed to a parameter of type
Workbook or UserForm; `As RegExp` in a project that also references Scripting; a form whose name the
project file spells in another case. No project is newly
refused. What is left (a project can count twice):

| Cause | Projects |
| --- | ---: |
| `UserForm.StartUpPosition` is missing | 5 |
| code that does not parse | 8 |
| a type of a library this machine lacks (ADODB, Word, others) | 4 |
| a required argument is missing | 4 |
| other cases, one to three projects each | 14 |
