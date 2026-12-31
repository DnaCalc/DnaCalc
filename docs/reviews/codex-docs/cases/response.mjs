import { COUNTA, ROWS, COUNTBLANK } from "dnacalc/functions";
import { Engine, Cells } from "dnacalc";

const engine = new Engine();
for (const [name, scores] of [
    ["skipped", [12, , 18]],
    ["undefined", [12, undefined, 18]],
    ["null", [12, null, 18]]
]) {
    const book = engine.newWorkbook();
    book.set("A1:A3", scores);
    book.set("B1", "=COUNTA(A1:A3)");
    book.set("B2", "=B1/ROWS(A1:A3)");
    const reopened = engine.openWorkbook(book.save(), name + ".xlsx");
    console.log(name, "array", COUNTA(scores), "of", ROWS(scores),
                "blanks", COUNTBLANK(scores), "as cells", engine.COUNTA(new Cells(scores)),
                "saved", reopened.get("B1"), "rate", reopened.get("B2"), "middle", reopened.get("A2"));
}
engine.close();
