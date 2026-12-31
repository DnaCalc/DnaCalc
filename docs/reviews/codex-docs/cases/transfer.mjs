import { Engine } from "dnacalc";
for (const method of ["Copy", "Value2"]) {
    const engine = new Engine();
    const sales = engine.newWorkbook(), summary = engine.newWorkbook();
    sales.set("A1:B2", [[50, 80], [200, 120]]);
    summary.set("C1:C2", [10, 30]);
    const original = sales.application.get("Range", "B1:B2");
    const source = sales.application.get("Range", "A1:A2");
    const target = summary.application.get("Range", "C1:C2");
    console.log(method, "before", original.get("Value2"), source.get("Value2"), target.get("Value2"));
    if (method === "Copy") source.call("Copy", target);
    else target.set("Value2", source.get("Value2"));
    const first = sales.save(), second = summary.save();
    engine.close();
    const check = new Engine();
    console.log("Sales", check.openWorkbook(first, "sales.xlsx").get("A1:B2"));
    console.log("Summary", check.openWorkbook(second, "summary.xlsx").get("C1:C2"));
    check.close();
}
