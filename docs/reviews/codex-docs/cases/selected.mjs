import { Engine } from "dnacalc";

const engine = new Engine();
const book = engine.newWorkbook().set("A1:A3", [100, 900, 200]);
for (const text of ["=SUM((A1,A3))", "=SUM(A1,A3)", "=A1+A3"]) {
    book.set("B1", text);
    console.log(text, book.get("B1"));
    try {
        for (const step of book.steps("B1")) console.log(step.text, step.value);
    } catch (error) {
        console.log("Refused", error.message);
    }
}
engine.close();
