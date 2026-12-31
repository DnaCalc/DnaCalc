import {Engine} from "dnacalc";
import {readFileSync,writeFileSync} from "node:fs";
for (const name of ["visible", "flag"]) {
    for (const step of ["application", "book", "full", "application-full"]) {
        const engine = new Engine();
        const book = engine.openWorkbook(readFileSync(name+".xlsx"), name+".xlsx");
        book.calculate(true);
        const app = book.application;
        const sheet = app.get("ActiveSheet");
        if (name === "flag") book.set("B6",false);
        if (book.get("C4") !== 225) throw Error("Wrong opening bill");
        if (name === "flag") book.set("B6",true);
        else sheet.get("Range","B3").get("Font").set("Strikethrough",true);
        if (step === "application") app.call("Calculate");
        else if (step === "application-full") app.call("CalculateFull");
        else book.calculate(step === "full");
        const amount = book.get("C4");
        console.log(name,step,amount);
        book.set("A7:B7",[["To collect",amount]]);
        writeFileSync("js-"+name+"-"+step+".xlsx",book.save());
        engine.close();
    }
}
