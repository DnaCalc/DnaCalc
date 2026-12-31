import { Engine } from "dnacalc";
import { Functions, PMT, VALUE, DATE } from "dnacalc/functions";
import assert from "node:assert/strict";

for (const locale of ["de-DE","it-IT","es-ES","da-DK","nl-NL","pt-BR","en-US"]) {
    const code = locale === "en-US" ? "#,##0" : "#.##0";
    const engine = new Engine({locale,excelVersion:2609});
    const calc = new Functions({locale,excelVersion:2609});
    console.log(locale,engine.DATE(10000,0,31),calc.DATE(10000,0,31),String(DATE(10000,0,31)));
    let count = 0;
    for (let principal=10000; principal<1000000; principal+=10000) {
        const label = engine.TEXT(principal,code);
        for (const caller of [engine,calc]) {
            assert.equal(caller.VALUE(label),principal);
            assert.equal(caller.PMT(0.0925/12,240,label),PMT(0.0925/12,240,principal));
        }
        if (VALUE(label)!==principal) {
            assert.equal(VALUE(label)*1000,principal);
            assert.equal(PMT(0.0925/12,240,label),PMT(0.0925/12,240,principal/1000));
            count++;
        }
    }
    console.log(locale,count,"smaller payments of 99");
    calc.close();
    engine.close();
}
