# DNA Calc for JavaScript

Excel's functions, formulas and workbooks in JavaScript and TypeScript, without Excel, in a browser or in Node 20 or later. It
is WebAssembly, needs no other package and sends nothing to a server.
[What holds in every language](https://github.com/DnaCalc/DnaCalc/blob/master/docs/guide/libraries/README.md) is on its own page.

Download the package from the [Releases page](https://github.com/DnaCalc/DnaCalc/releases):

```sh
npm install ./dnacalc-*.tgz
```

| Import | What it has | Its `.wasm` file |
|---|---|---|
| `dnacalc/functions` | the functions | 4 MB |
| `dnacalc/formulas` | also formulas | 7 MB |
| `dnacalc` | also workbooks | 44 MB |

A server that compresses files sends about a third of that. In a page, import the smallest that does the work.

## Functions

```js
import { PMT, XLOOKUP, STDEV_S } from "dnacalc/functions";
import { Engine, CellError, Unsupported, toSerial } from "dnacalc";

console.log(PMT(0.0925 / 12, 240, -250_000).toFixed(2));
console.log(XLOOKUP("milk", ["bread", "milk"], [18.5, 21.99]));
console.log(STDEV_S([2, 4, 4, 5]));
```

```text
2289.67
21.99
1.2583057392117916
```

A point in a function's name is written `_`. A flat array is one column; an array of arrays is rows. `null` is an empty
cell and `undefined` an argument left out.

## Settings

```js
const german = new Engine({ locale: "de-DE", now: toSerial(new Date(2026, 11, 24, 9, 30)), seed: 7, processor: "intel" });
console.log(german.TEXT(1234.5, "#.##0,00"), german.TEXT(german.TODAY(), "TTTT"), german.processor);
german.close();
```

```text
1.234,50 Donnerstag intel
```

## A formula

```js
const engine = new Engine();
const payment = engine.formula("=PMT(rate/12, months, -amount)", { rate: 0.0925, months: 240, amount: 250_000 });
console.log(payment.shown("#,##0.00"));

const total = engine.formula("=SUM(A1:A3)*B1").set("A1:A3", [1, 2, 3]).set("B1", 10);
console.log(total.value, total.reads.join());
for (const problem of engine.formula("=SUM(A1, (2)").problems) console.log(problem.start, problem.message);
```

```text
2,289.67
60 Sheet1!A1:A3,Sheet1!B1
12 expected ')'
```

## A workbook

```js
const book = engine.newWorkbook();
book.set("A1:B3", [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]);
book.set("A4", "Payment").set("B4", "=PMT(B3/12, B2, -B1)");
console.log(book.get("B4").toFixed(2), book.formula("B4"));

book.set("B3", 0.115);
for (const step of book.steps("B4")) console.log("  ".repeat(step.depth) + step.text, "=", +step.value.toFixed(4));

const file = book.save(); // the bytes of an .xlsx file
const again = engine.openWorkbook(file, "loan.xlsx");
console.log(again.get("A4"), again.get("Sheet1!B4").toFixed(2));
```

```text
2289.67 =PMT(B3/12, B2, -B1)
    B3 = 0.115
  B3/12 = 0.0096
  B2 = 240
    B1 = 250000
  -B1 = -250000
PMT(B3/12, B2, -B1) = 2666.0741
Payment 2666.07
```

An Excel error is a value, with one object for each kind. A call that DNA Calc refuses throws `DnaCalcError`.

```js
book.set("E1", "=1/0");
console.log(String(book.get("E1")), book.get("E1") === CellError.DIV);
try {
    book.get("NoSuchSheet!A1");
} catch (why) {
    console.log("refused:", why.message);
}
```

```text
#DIV/0! true
refused: "NoSuchSheet!A1" names no cells of this workbook
```

A cell that DNA Calc cannot calculate yet gives `Unsupported`, which is not an empty cell. `book.why` has the reason.

```js
book.set("E2", '=STOCKHISTORY("MSFT", 46000)');
console.log(String(book.get("E2")), book.get("E2") === Unsupported, typeof book.why("E2"));
```

```text
unsupported true string
```

## A function of your own

It gets what the cells hold: a number, a text, `true` or `false`, `null` for an empty cell, a `CellError`, or rows for several cells.
Nothing is converted, so `"0"` and `"FALSE"` are texts, and those are true to JavaScript. An exception in it gives `#VALUE!`,
and `engine.failure(name)` keeps it. To answer nothing gives 0, as an empty cell does.

```js
engine.define("RATE_FOR", (score) => {
    if (typeof score !== "number") return CellError.NA; // an empty cell, a text or an error is no low score
    return score >= 700 ? 0.0925 : 0.115;
});
book.set("B3", "=RATE_FOR(712)");
console.log(book.get("B3"), book.get("B4").toFixed(2));
```

```text
0.0925 2289.67
```

## Excel's object model

`application` is Excel's `Application`, and asking for it makes this workbook active. It works by name: `get`, `set` and `call`.

```js
const excel = book.application;
excel.get("Range", "B4").set("NumberFormat", "#,##0.00");
excel.get("ActiveWorkbook").get("Worksheets").call("Add").set("Name", "Notes");
console.log(excel.get("Range", "Sheet1!B4").get("Text"), excel.get("ActiveWorkbook").get("Worksheets").get("Count"));
```

```text
2,289.67 2
```

## Which functions there are

```js
const lookup = engine.list().find((one) => one.name === "XLOOKUP");
console.log(lookup.signature);
console.log(lookup.description);
engine.close();
```

```text
XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])
The item matching a search in one array, taken from another, with a fallback and match options
```

## After closing

Closing the engine closes its workbooks and formulas. A call on one that is closed is refused.

```js
try {
    console.log(book.get("B4"));
} catch (why) {
    console.log("refused:", why.message);
}
```

```text
refused: the engine is closed
```

In a page without a bundler, serve the files of the package and import `./dnacalc/index.js`; each `.wasm` file is read from
beside it. The type definitions give an editor every function with its arguments.
