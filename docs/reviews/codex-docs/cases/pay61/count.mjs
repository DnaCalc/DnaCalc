import { Formulas } from "dnacalc/formulas";

const excel = new Formulas();
for (const approved of [false, true]) {
    for (const count of ["IF(D1,D2,)", "IF(D1,D2,0)"]) {
        const total = excel.formula("=IFERROR(SUM(TAKE(B2:B4," + count + ",1)),0)");
        total.set("B2:B4", [75, 250, 330]).set("D1", approved).set("D2", 2);
        console.log(total.text, "is", total.value);
        for (const step of total.steps)
            console.log(step.text, "=", step.value === undefined ? "not needed" : step.value);
        console.log("F9 on", count, "gives", total.part(count));
    }
}
excel.close();
