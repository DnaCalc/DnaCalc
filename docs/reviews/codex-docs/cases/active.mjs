import { Engine } from "dnacalc";
import { readFileSync, writeFileSync } from "node:fs";

for (const [file, address] of [["play.xlsx", "B2"], ["selected.xlsx", "B3"]]) {
    for (const explicit of [false, true]) {
        const output = (explicit ? "js-control-" : "js-active-") + file;
        const e = new Engine();
        const book = e.openWorkbook(readFileSync(file), file);
        const app = book.application;
        if (explicit) app.get("Range", address).call("Select");
        console.log(file, "active", app.get("ActiveCell").get("Address"),
                    "selection", app.get("Selection").get("Address"));
        app.get("ActiveCell").set("Value2", "Hello from C");
        writeFileSync(output, book.save());
        e.close();
        const next = new Engine();
        const again = next.openWorkbook(readFileSync(output), output);
        console.log(output, again.get("A1"), again.get(address));
        next.close();
    }
}
