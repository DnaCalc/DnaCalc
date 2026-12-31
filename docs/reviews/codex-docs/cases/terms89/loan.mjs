import { PMT, VALUE } from "dnacalc/functions";
import { Engine, toSerial } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

console.log(PMT(0.0925 / 12, 240, -250_000).toFixed(2));
const german = new Engine({ locale: "de-DE", now: toSerial(new Date(2026,11,24,9,30)), seed: 7, processor: "intel" });
console.log(german.TEXT(1234.5, "#.##0,00"), german.TEXT(german.TODAY(), "TTTT"), german.processor);
const book = german.openWorkbook(readFileSync("loan.xlsx"),"loan.xlsx");
const amount = book.get("B5");
console.log(amount, VALUE(amount), german.VALUE(amount));
book.set("B8", -PMT(book.get("B4")/12, book.get("B3"), amount));
book.set("B9", -german.PMT(book.get("B4")/12, book.get("B3"), amount));
book.set("B11", -PMT(book.get("B4")/12, book.get("B3"), book.get("B2")));
book.calculate(true);
console.log(book.get("A8:C11"));
writeFileSync("node.xlsx",book.save());
german.close();
