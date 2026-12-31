import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

const e = new Engine();
const w = e.newWorkbook();
const names = w.application.get("ActiveWorkbook").get("Names");
const definition = '=TEXT(1500,"#,##0.00")';
names.call("Add", "Goods", definition);
names.call("Add", "Delivery", "=75");
w.set("A1:A8", ["Goods", "Delivery", "Paid", "Bill", "Balance", "Preview", "Collection", "After VALUE"]);
w.set("B1", "=Goods").set("B2", "=Delivery").set("B3", 75);
const formula = "=SUM(Goods,Delivery)";
w.set("B4", formula).set("B5", "=B4-B3");
const Goods = w.get("B1"), Delivery = w.get("B2");
const preview = e.formula(formula, { Goods, Delivery });
console.log("direct", e.SUM(Goods, Delivery), "sheet", w.get("B4"));
console.log("arguments", preview.problems, preview.reads, preview.steps.map(s => s.value));
w.set("B6", preview.value).set("B7", '=IF(B6<=B3,"PAID","COLLECT")');
preview.name("Goods", definition);
console.log("definition", preview.problems, preview.reads, preview.steps.map(s => s.value));
w.set("B8", e.formula(formula, { Goods: e.VALUE(Goods), Delivery }).value);
console.log("cell", e.formula("=ISREF(Goods)", { Goods }).value, w.get("B7"));
w.application.get("Range", "A1:B8").set("ColumnWidth", 18);
writeFileSync("node.xlsx", w.save());
e.close();

const again = new Engine();
console.log(again.openWorkbook(readFileSync("node.xlsx"), "node.xlsx").get("B1:B8").flat());
again.close();
