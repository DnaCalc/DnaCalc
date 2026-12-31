import { Engine } from "dnacalc";
const engine = new Engine({seed: 3});
const f = engine.formula("=IF(RAND()<0.5,A1,A2)").set("A1:A2", [100, 200]);
console.log(f.value, f.reads.join());
console.log(f.value, f.reads.join());
engine.close();
