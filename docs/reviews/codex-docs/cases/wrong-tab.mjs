import { Engine } from "dnacalc";

function show(book) {
    const excel = book.application;
    console.log("First and active", excel.get("ActiveWorkbook").get("Worksheets", 1).get("Name"),
                excel.get("ActiveSheet").get("Name"));
    console.log("B1 by address and Range", book.get("B1"), excel.get("Range", "B1").get("Value2"));
    console.log("Sheet1 and Notes", book.get("Sheet1!B1"), book.get("Notes!B1"));
}

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:B1", [["Amount", 250000]]);
const excel = book.application;
excel.get("ActiveWorkbook").get("Worksheets").call("Add").set("Name", "Notes");
show(book);
book.set("B1", 10);
show(book);
const file = book.save();
engine.close();

const next = new Engine();
show(next.openWorkbook(file, "two.xlsx"));
next.close();
