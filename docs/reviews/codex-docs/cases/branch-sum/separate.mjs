import {Engine} from "dnacalc";

for (const separate of [false,true]) {
    for (const readOld of [false,true]) {
        const first = new Engine(), second = new Engine();
        const north = first.newWorkbook();
        const south = (separate ? second : first).newWorkbook();
        north.set("B2:B3", [100, 200]);
        south.set("B2:B3", [400, 500]);
        south.set("D2:D3", [120, 240]);
        const a = north.application, b = south.application;
        const x = a.get("Range", "B2:B3");
        if (readOld) console.log("Past", b.get("Range", "D2:D3").get("Value2"));
        const y = b.get("Range", "B2:B3");
        const fn = b.get("WorksheetFunction");
        console.log(separate, readOld, x.get("Value2"), y.get("Value2"));
        console.log(fn.call("Sum", x, y), fn.call("Sum", y, x),
                    fn.call("Sum", x.get("Value2"), y.get("Value2")));
        first.close();
        second.close();
    }
}
