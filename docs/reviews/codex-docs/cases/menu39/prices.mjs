import { Engine } from "dnacalc";
const engine = new Engine();
const codes = [101,102], prices = [[150,75],[400,200]];
console.log(engine.ROWS(codes), engine.COLUMNS(codes));
for (const code of codes) console.log(code, engine.XLOOKUP(code,codes,prices));
engine.close();
