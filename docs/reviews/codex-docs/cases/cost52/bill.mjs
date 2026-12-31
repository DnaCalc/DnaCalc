import { Engine } from 'dnacalc';
import { writeFileSync, readFileSync } from 'node:fs';
for (const mode of ['read','full','label','range','rewrite']) {
    const setup = new Engine();
    const file = 'Prices.xlsx';
    writeFileSync(file, setup.newWorkbook().set('A1:B1',[['Price',150]]).save());
    setup.close();
    const engine = new Engine();
    const prices = engine.openWorkbook(readFileSync(file),file);
    const order = engine.newWorkbook();
    const link = "='[Prices.xlsx]Sheet1'!$B$1";
    order.set('A1:A3',['Price','Units','Due']);
    order.set('B1',link).set('B2',3).set('B3','=B1*B2');
    const first = order.get('B3');
    prices.set('B1',250).calculate(true);
    writeFileSync(file, prices.save());
    if (mode === 'label') console.log(order.application.get('Range','A1').get('Text'));
    if (mode === 'range') console.log(order.application.get('Range','B3').get('Value2'));
    if (mode === 'rewrite') order.set('B1',link);
    if (mode !== 'read') order.calculate(true);
    console.log(mode, first, prices.get('B1'), order.get('B1'), order.get('B3'), order.steps('B3').at(-1).value);
    writeFileSync('js-'+mode+'.xlsx', order.save());
    engine.close();
}
