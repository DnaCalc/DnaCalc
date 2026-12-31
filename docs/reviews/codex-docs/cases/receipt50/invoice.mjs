import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";
for (const locale of ["en-US","de-DE","en-ZA","fi-FI","fr-FR"]) {
    for (const name of ["rule","direct"]) {
        const engine = new Engine({locale});
        const book = engine.openWorkbook(readFileSync(name+".xlsx"),name+".xlsx");
        book.calculate(true);
        const sheet = book.application.get("ActiveSheet");
        sheet.get("Range","A1:E3").set("ColumnWidth",16);
        book.set("D1:E1",[["Using local","Using standard"]]);
        for (const row of ["2","3"]) {
            const price = sheet.get("Range","C"+row);
            const display = price.get("DisplayFormat");
            const local = sheet.get("Range","D"+row);
            const standard = sheet.get("Range","E"+row);
            local.set("Value2",price.get("Value2"));
            standard.set("Value2",price.get("Value2"));
            local.set("NumberFormatLocal",display.get("NumberFormatLocal"));
            standard.set("NumberFormat",display.get("NumberFormat"));
            console.log(locale,name,row,display.get("NumberFormatLocal"),
                display.get("NumberFormat"),local.get("Text"),standard.get("Text"));
        }
        writeFileSync("js-"+name+"-"+locale+".xlsx",book.save());
        engine.close();
    }
}
