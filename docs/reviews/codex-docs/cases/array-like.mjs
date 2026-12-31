import { Engine } from "dnacalc";
import { SUM } from "dnacalc/functions";

const prices = { 0: 18.50, 1: 21.99, length: 2 };
const engine = new Engine();
for (const input of [prices, Array.from(prices), Float64Array.from(prices)]) {
    const book = engine.newWorkbook();
    console.log(input.constructor.name);
    try {
        console.log("total", SUM(input));
    } catch (error) {
        console.log("total", error.message);
    }
    try {
        book.set("B1:B2", input);
        console.log("prices", book.get("B1:B2"));
    } catch (error) {
        console.log("prices", error.message);
    }
    book.close();
}
engine.close();
