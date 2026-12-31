import { Engine } from "dnacalc";
import { writeFileSync } from "node:fs";

const engine = new Engine();
const book = engine.newWorkbook();
book.set("A1:B3", [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]);
book.set("A4", "Payment").set("B4", "=PMT(B3/12, B2, -B1)");
book.set("B3", 0.115);
book.set("C4", "Previous payment").set("D4", 2300);
for (const formula of ["=PMT(B3/12, B2, -B1)",
                       "=IFERROR(PMT(B3/12, B2, -B1), D4)",
                       "=IFERROR(PMT(B3/12, B2, -B1), 2300)"]) {
    book.set("B4", formula);
    console.log(formula, book.get("B4"));
    try {
        for (const step of book.steps("B4")) console.log("  ".repeat(step.depth) + step.text, "=", +step.value.toFixed(4));
    } catch (error) {
        console.log(error.message);
        writeFileSync("fallback-js.xlsx", book.save());
        for (const step of book.steps("B4")) {
            if (step.value === undefined) console.log(step.text, "unused");
            else if (step.depth === 0) console.log("Payment", step.value.toFixed(2));
        }
    }
}
engine.close();
