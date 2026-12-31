import { Engine } from "dnacalc";
for (const locale of ["en-US", "en-ZA", "en-GB", "de-DE"]) {
    const engine = new Engine({locale});
    const book = engine.newWorkbook();
    book.application.get("Range", "A1").set("ColumnWidth", 17);
    console.log(locale);
    for (const [expr, fmt] of [["=0.0925", "0.00%"],
         ["=PMT(0.0925/12,240,-250000)", "#,##0.00"]]) {
        book.set("A1", expr);
        const area = book.application.get("Range", "A1");
        area.set("NumberFormat", fmt);
        const preview = engine.formula(expr);
        const local = area.get("NumberFormatLocal");
        console.log(fmt, preview.shown(fmt), area.get("Text"), local, preview.shown(local));
    }
    engine.close();
}
