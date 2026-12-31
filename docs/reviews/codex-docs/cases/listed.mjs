import * as functions from "dnacalc/functions";
import { Engine } from "dnacalc";

const engine = new Engine();
const missing = engine.list().filter(row =>
    row.available && !functions[row.name.replaceAll(".", "_")]
);
console.log(missing.map(row => row.name));
console.log(typeof engine.LET, typeof functions.LET);
console.log(engine.formula("=LET(price,10,price*2)").value);
engine.close();
