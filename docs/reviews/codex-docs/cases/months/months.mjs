import { Engine } from 'dnacalc';
for (const locale of ["de-DE","de-AT","nl-NL","cs-CZ","en-GB"]) {
    const engine = new Engine({ locale });
    const b = engine.newWorkbook();
    b.application.get("Range", "A1:C13").set("ColumnWidth", 24);
    for (let i=1; i<=12; ++i) {
        b.set("A"+i, '=DATE(2026,'+i+',24)');
        const r = b.application.get("Range", "A"+i);
        r.set("NumberFormat","d-mmm-yyyy");
        b.enter("B"+i, r.get("Text"));
        b.set("C"+i, i === 3 ? 250 : 100);
    }
    for (const col of ["A","B"]) {
        b.set(col+"13", '=SUMIF('+col+'1:'+col+'12,"<="&DATE(2026,12,31),C1:C12)');
    }
    const data = b.save();
    engine.close();
    const check = new Engine({ locale });
    const again = check.openWorkbook(data, "months.xlsx");
    const lost = again.get("A1:B12").filter(([a,b]) => a !== b).map(row => row[1]);
    console.log(locale, JSON.stringify(lost), again.get("A13"), again.get("B13"));
    check.close();
}
