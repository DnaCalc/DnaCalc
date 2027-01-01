// A workbook as the model, a function of ours in it, its formula looked into, and Excel's object model for the looks. The same as
// loan.c, loan.py and Loan/Program.cs.
import { writeFile } from "node:fs/promises";
import { CellError, Engine } from "dnacalc";

const engine = new Engine();
engine.define("RATE_FOR", (score) => (typeof score !== "number" ? CellError.NA : score >= 700 ? 0.0925 : 0.115));

const book = engine.newWorkbook();
book.set("A1:B3", [["Amount", 250_000], ["Months", 240], ["Score", 712]]);
book.set("A4", "Payment").set("B4", "=PMT(RATE_FOR(B3)/12, B2, -B1)");
console.log("payment at 712:", book.get("B4").toFixed(2));
book.set("B3", 640);
console.log("payment at 640:", book.get("B4").toFixed(2));

book.set("B5", "=B4*B2-B1");
for (const step of book.steps("B5")) console.log(`  ${step.text} = ${step.value.toFixed(2)}`);

book.set("D1", "=SORT(B1:B3)");
console.log("a spill:", book.get("D1:D3").flat().map((one) => +one.toFixed(2)));
book.set("E1", "=1/0");
console.log("an Excel error is a value:", String(book.get("E1")));

const excel = book.application;
excel.get("Range", "A1:A4").get("Font").set("Bold", true);
const sheets = excel.get("ActiveWorkbook").get("Worksheets");
sheets.call("Add").set("Name", "Notes");
console.log("sheets:", sheets.get("Count"), "active:", excel.get("ActiveSheet").get("Name"));
await writeFile("loan-from-javascript.xlsx", book.save());
engine.close();
