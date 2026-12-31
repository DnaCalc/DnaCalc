import { Engine, toDate, toSerial } from "dnacalc";
import { writeFileSync } from "node:fs";

const engine = new Engine({ processor: "amd", locale: "en-US" });
const book = engine.newWorkbook();
book.set("A1:G1", [["Start UTC", "Via Date", "Source", "Copied", "Fee", "Via Date fee", "Serial fee"]]);
for (let row = 2; row <= 6; ++row) {
    book.set("A" + row, `=DATE(2026,3,29)+TIME(${row - 2},30,0)`);
    const serial = book.get("A" + row);
    const date = toDate(serial);
    book.set("B" + row, date);
    book.set("H" + row, serial);
    for (const [input, display] of [["A", "C"], ["B", "D"]]) {
        book.set(display + row, `=TEXT(${input}${row},"yyyy-mm-dd hh:mm")`);
    }
    for (const [input, fee] of [["A", "E"], ["B", "F"], ["H", "G"]]) {
        book.set(fee + row, `=IF(${input}${row}<DATE(2026,3,29)+TIME(2,0,0),75,0)`);
    }
    console.log(row, serial, date.toString(), toSerial(date));
}
for (const col of "EFG") book.set(col + 7, `=SUM(${col}2:${col}6)`);
const file = book.save();
writeFileSync("schedule.xlsx", file);
const again = engine.openWorkbook(file, "schedule.xlsx");
again.calculate(true);
console.log(again.get("C2:G6"));
console.log("Totals", again.get("E7:G7"));
engine.close();
