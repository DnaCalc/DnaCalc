import { Engine } from 'dnacalc';
import { readFileSync,writeFileSync } from 'node:fs';

for (const mode of ['first','save','full','range','sum']) {
    const engine = new Engine();
    const prices = engine.openWorkbook(readFileSync('Sales.xlsx'),'Sales.xlsx');
    const order = engine.newWorkbook();
    order.set('A1:B4',[['Product','Milk'],['Units',3],['Price',null],['Due',null]]);
    order.set('B3',`=XLOOKUP(B1,'[Sales.xlsx]Sheet1'!A2:A4,'[Sales.xlsx]Sheet1'!B2:B4,"Hold")`);
    order.set('B4','=IF(ISNUMBER(B3),B2*B3,"Hold")');
    if (mode === 'sum') order.set('A5','Check').set('B5',"=SUM('[Sales.xlsx]Sheet1'!B2:B4)");
    if (order.get('B4') !== 450) throw Error('Wrong initial bill');
    if (mode !== 'first') writeFileSync('js-milk-'+mode+'.xlsx',order.save());
    order.set('B1','Tea');
    if (mode === 'full') order.calculate(true);
    if (mode === 'range') console.log('Range',order.application.get('Range','B4').get('Value2'));
    console.log(mode,prices.get('B4'),order.get('B3'),order.get('B4'));
    writeFileSync('js-tea-'+mode+'.xlsx',order.save());
    engine.close();
}
