import { Engine } from "dnacalc";

const engine = new Engine();
for (const text of ["=LET(fee,20,A1+fee)", "=LET(FEE,20,A1+fee)", "=A1+fee"]) {
    const f = engine.formula(text, { fee: 85 }).set("A1", 100);
    const fee = f.steps.find(step => step.text === "fee");
    console.log(text, f.value, fee.start, fee.value, f.part(fee.text), f.part("A1+fee"), f.part(fee.text, fee.start));
}
engine.close();
