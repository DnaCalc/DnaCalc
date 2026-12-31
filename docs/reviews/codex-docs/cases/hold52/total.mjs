import { Engine } from 'dnacalc';
import { readFileSync,writeFileSync } from 'node:fs';
for (const name of ['close','guide','error','blank','zero','known']) {
    const engine = new Engine();
    const prices = engine.openWorkbook(readFileSync(name+'/Prices.xlsx'),'Prices.xlsx');
    prices.calculate(true);
    const statement = engine.newWorkbook();
    statement.set('A1:A6',['Cash','Share','Credit','Total','Direct','Count']);
    for (let row=1;row<=3;row++) statement.set('B'+row,"='[Prices.xlsx]Sheet1'!B"+row);
    statement.set('B4','=IF(COUNT(B1:B3)=3,SUM(B1:B3),"Hold")');
    statement.set('B5',"=SUM('[Prices.xlsx]Sheet1'!B1:B3)");
    statement.set('B6','=COUNT(B1:B3)');
    statement.calculate(true);
    console.log(name,String(prices.get('B2')),String(prices.get('B4')),
        String(statement.get('B2')),String(statement.get('B4:B6')),statement.why('B2'));
    writeFileSync(name+'/js.xlsx',statement.save());
    engine.close();
}
