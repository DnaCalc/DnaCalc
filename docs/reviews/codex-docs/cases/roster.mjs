import { Engine } from "dnacalc";
const engine = new Engine();
for (const sheet of ["Roster", "Names"]) {
    const f = engine.formula(`=fee*COUNTA(${sheet}!A1:A3)`, {fee: 25});
    f.set(`${sheet}!A1:A3`, [10, 11, 12]);
    console.log(sheet, f.problems, String(f.value));
    f.set(`${sheet}!A1`, 19);
    console.log(sheet, f.problems, String(f.value));
}
engine.close();
