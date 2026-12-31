import {Engine} from 'dnacalc';
import {readFileSync} from 'node:fs';

for (const filename of ['manual.xlsx','auto.xlsx','amounts.xlsx']) {
    const engine = new Engine();
    const book = engine.openWorkbook(readFileSync(filename),filename);
    for (const phase of ['opened', 'after reading C3', 'calculated']) {
        if (phase === 'calculated') book.calculate();
        const colors = ['A2','C2','A3','C3'].map(address => {
            const cell = book.application.get('Range',address);
            if (cell.get('FormatConditions').get('Count') !== 2) throw Error(address);
            return cell.get('DisplayFormat').get('Interior').get('Color');
        });
        const amount = book.get('C3');
        console.log(filename, phase, amount, colors.map(c=>c.toString(16)),
                    'branches in red', [colors[0],colors[2]].filter(c=>c===0x2222ff).length);
    }
    engine.close();
}
