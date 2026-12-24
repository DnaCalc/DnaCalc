// Excel's functions alone: a mortgage, and a price list looked up. The same as mortgage.c, mortgage.py and Mortgage/Program.cs.
import { COUNTIF, PMT, TEXT, XLOOKUP } from "../js/functions.js";

console.log("payment:", PMT(0.0925 / 12, 240, -250_000).toFixed(2));

// An array of rates gives an array of payments, as in a formula.
const [payments] = PMT([[0.08 / 12, 0.09 / 12, 0.1 / 12]], 240, -250_000);
console.log("at 8%, 9%, 10%:", ...payments.map((one) => one.toFixed(2)));

// COUNTIF takes only cells, so its array goes in cells.
const items = ["bread", "milk", "rice"], prices = [18.5, 21.99, 34];
console.log("milk:", XLOOKUP("MILK", items, prices));
console.log("over 20:", COUNTIF(prices, ">20"));
console.log("no such item:", String(XLOOKUP("tea", items, prices)));
console.log("in words:", TEXT(new Date(2026, 11, 24), "dddd d mmmm yyyy"));
