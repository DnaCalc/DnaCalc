import { COUNTIF, PMT } from "dnacalc/functions";

for (const rates of [[0.08, 0.09, 0.10], [0.09, 0.10], [0.10]]) {
    const result = PMT([rates.map(rate => rate / 12)], 240, -250_000);
    console.log("rates", rates, "returned", result);
    try {
        const [payments] = result;
        console.log("payments:", ...payments.map(one => one.toFixed(2)));
    } catch (error) {
        console.log("cannot print:", error.message);
    }
    console.log("over 2300:", String(COUNTIF(result, ">2300")));
    const rows = Array.isArray(result) ? result : [[result]];
    console.log("kept as a row:", ...rows[0].map(one => one.toFixed(2)));
    console.log("over 2300:", COUNTIF(rows, ">2300"));
}
