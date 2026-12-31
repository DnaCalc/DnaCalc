import { Engine } from "dnacalc";
import { PMT, COUNTIF } from "dnacalc/functions";
import assert from "node:assert/strict";

const engine = new Engine();
const rates = [[0.08, 0.09, 0.10]];
const terms = [120, 240];
const text = "=PMT(rate/12, months, -amount)";
const payment = engine.formula(text, {rate: 0.0925, months: 240, amount: 250_000});
console.log(payment.shown("#,##0.00"));
for (const [rate, months] of [[rates, 240], [0.09, terms]]) {
    try {
        console.log(engine.formula(text, {rate, months, amount: 250_000}).value);
    } catch (error) {
        console.log(error.message);
    }
}

const offers = engine.formula(text, {amount: 250_000});
offers.set("B1:D1", rates).set("A2:A3", terms);
offers.name("rate", "=Sheet1!$B$1:$D$1");
offers.name("months", "=Sheet1!$A$2:$A$3");
console.log(offers.shown("#,##0.00"));
const direct = PMT([rates[0].map(r => r / 12)], terms, -250_000);
assert.deepEqual(offers.problems, []);
assert.deepEqual(offers.value, direct);
console.log("At most 2300:", COUNTIF(direct, "<=2300"));
engine.close();
