import {Engine} from "dnacalc";
import {readFileSync, writeFileSync} from "node:fs";
for (let [locale,payment] of [['fr-CA','150 $'],['en-CA','$150'],['fr-CH','CHF 150'],['it-CH','CHF 150'],['de-CH','CHF 150'],
 ...['sv-SE','pl-PL','da-DK','ru-RU','cs-CZ','hu-HU','nb-NO','de-DE'].map(l=>[l,null])]) {
 const e=new Engine({locale});
 const b=e.openWorkbook(readFileSync('bill.xlsx'),'bill.xlsx');
 if(!payment) {
  b.set('A6','Receipt'); b.set('B6','=DOLLAR(150,2)');
  b.set('A7','Read back'); b.set('B7','=VALUE(B6)');
  b.calculate(true);
  payment=b.get('B6');
 }
 b.enter('B2',payment);
 b.calculate(true);
 console.log(locale,JSON.stringify(b.get('B2:B7')),String(e.VALUE(payment)));
 writeFileSync(locale+'-js.xlsx',b.save());
 e.close();
}
