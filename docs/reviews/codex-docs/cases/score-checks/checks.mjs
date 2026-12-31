import { Engine } from "dnacalc";

for (const mode of ["no check", "check", "check twice", "blank", "broken"]) {
    const engine = new Engine();
    const calls = [];
    engine.define("RATE_FOR", (score) => {
        calls.push(score);
        return score >= 700 ? 0.0925 : 0.115;
    });
    const text = ({blank: "=RATE_FOR(A1)", broken: "=RATE_FOR(712"})[mode] ?? "=RATE_FOR(712)";
    const preview = engine.formula(text);
    if (calls.length) throw Error("Unexpected call at setup");
    const count = ({"no check": 0, "check twice": 2})[mode] ?? 1;
    for (let j = 0; j < count; j++)
        console.log(mode, preview.problems, "before workbook", calls);
    if (mode !== "blank" && mode !== "broken") {
        const book = engine.newWorkbook();
        book.set("A1:B3", [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]);
        book.set("A4", "Payment").set("B4", "=PMT(B3/12, B2, -B1)");
        book.set("B3", text);
        console.log(mode, book.get("B4").toFixed(2), "after quote", calls);
    }
    engine.close();
}
