import { Engine } from 'dnacalc';
import { readFileSync, writeFileSync } from 'node:fs';

for (const [name, address, end] of [['inside','A4',4],['shorter','A4',3],['below','A5',4]]) {
    const text = '=SUM(A1:A'+end+')*B1';
    const file = 'js-'+name+'.xlsx';
    const engine = new Engine();
    const total = engine.formula(text).set('A1:A3',[1,2,3]).set('B1',10);
    total.place(address);
    console.log(name, address, total.problems, total.value, total.reads);
    const book = engine.newWorkbook();
    book.set('A1:A3',[1,2,3]).set('B1',10);
    book.set('B2','Preview').set('C2',total.value);
    book.set('B3','Bill').set(address,text).set('C3','='+address);
    console.log('First',book.get(address),book.get('C3'),book.why(address));
    book.calculate(true);
    console.log('Full',book.get(address),book.get('C3'));
    console.log('Last step', book.steps(address).at(-1));
    writeFileSync(file,book.save());
    engine.close();
    const check = new Engine();
    const copy = check.openWorkbook(readFileSync(file),file);
    copy.calculate(true);
    console.log('Reopened',copy.get('C2:C3'));
    check.close();
}
