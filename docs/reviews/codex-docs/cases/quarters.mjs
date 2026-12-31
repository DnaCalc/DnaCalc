import { Engine } from "dnacalc";

const engine = new Engine();
const quarters = engine.formula("=Q1+Q2", { Q1: 125, Q2: 375 });
const names = engine.formula("=sales_Q1+sales_Q2", { sales_Q1: 125, sales_Q2: 375 });
const cells = engine.formula("=Q1+Q2").set("Q1:Q2", [125, 375]);
for (const test of [quarters, names, cells]) {
    console.log(test.value, test.reads, test.problems);
}
engine.close();
