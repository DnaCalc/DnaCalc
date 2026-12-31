import { Engine } from "dnacalc";
import { writeFileSync } from "node:fs";

const amount = "=IF(NOW()>=DATE(2026,12,24)+TIME(9,0,0),1200,0)";

function run(tag, date1904, now) {
    const engine = new Engine({date1904, now, processor: "amd", seed: 7});
    const reading = engine.NOW();
    const preview = engine.formula(amount);
    const book = engine.newWorkbook();
    book.application.get("ActiveWorkbook").set("Date1904", date1904);
    book.set("A1:C1", [["As of", "Due", "Preview"]]);
    book.set("A2", '=TEXT(NOW(),"yyyy-mm-dd hh:mm")');
    book.set("B2", amount).set("C2", preview.value);
    book.calculate(true);
    console.log(tag, now, reading, engine.TEXT(reading, "yyyy-mm-dd hh:mm"), book.get("A2:C2"));
    writeFileSync("js-" + tag + ".xlsx", book.save());
    engine.close();
    return reading;
}

const standard = new Engine();
const start = standard.DATE(2026, 12, 24) + standard.TIME(9, 30, 0);
standard.close();
for (const use1904 of [false, true]) {
    const year = use1904 ? "1904" : "1900";
    const captured = run(year, use1904, start);
    run(year + "-replay", use1904, captured);
    run(year + "-repeat", use1904, start);
}
