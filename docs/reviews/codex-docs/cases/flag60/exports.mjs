import { Engine } from "dnacalc";
import fs from "node:fs";
import assert from "node:assert/strict";
for(const locale of ['en-US','de-DE','fr-FR','fi-FI','en-ZA','nl-NL','it-IT','es-ES']){
 const engine=new Engine({locale});
 engine.define("BALANCE_FOR",(amount,paid)=>paid?0:amount);
 const b=engine.openWorkbook(fs.readFileSync(locale+'.xlsx'),locale+'.xlsx');
 b.calculate(true);
 let sum=0;
 for(const [amount,word,digit,paid,byWord,byDigit] of b.get('A2:F31')){
   assert.equal(word,paid?'TRUE':'FALSE');assert.equal(digit,paid?'1':'0');
   assert.equal(byWord,paid?0:amount);assert.equal(byDigit,byWord);sum+=byWord;
 }
 assert.deepEqual(b.get("E32:F32"),[[sum,sum]]);
 console.log(locale,sum);
 fs.writeFileSync("node-"+locale+".xlsx",b.save());
 engine.close();
}
