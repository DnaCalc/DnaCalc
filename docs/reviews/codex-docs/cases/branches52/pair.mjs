import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve, basename, dirname } from "node:path";

for (const kind of ['same','different']) {
    const paths = [resolve('North/Sales.xlsx'),resolve(kind==='same'?'South/Sales.xlsx':'South/Other.xlsx')];
    for (const opened of ['NS','SN']) for (const entered of ['NS','SN']) {
        const engine = new Engine();
        const books = [...opened].map(k => {
            const path = paths['NS'.indexOf(k)];
            return engine.openWorkbook(readFileSync(path),path);
        });
        const summary = engine.newWorkbook();
        summary.set('A1:A3',['North','South','Total']);
        for (const k of entered) {
            const i = 'NS'.indexOf(k);
            const path = paths[i];
            summary.set('B'+(i+1),"='"+dirname(path)+"/["+basename(path)+"]Sheet1'!$B$1");
        }
        summary.set('B3','=SUM(B1:B2)').calculate(true);
        const output = ['js',kind,opened,entered].join('-')+'.xlsx';
        console.log(output,summary.get('B1:B3'));
        writeFileSync(output, summary.save());
        engine.close();
    }
}
