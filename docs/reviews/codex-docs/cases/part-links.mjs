import { readFileSync } from "node:fs";
const read = path => readFileSync(path, "utf8");
const dir = "docs/guide/ui-explorer/";
const parts = JSON.parse(read(dir + "parts.json"));
const source = read(dir + "capture.mjs");
const links = parts.map(p => [p.id, p.source]);
const concepts = source.slice(source.indexOf("concepts: Object.fromEntries"), source.indexOf("}).map(([id, source])"));
for (const [, id, target] of concepts.matchAll(/(\w+): '([^']+)'/g)) links.push([id, target]);
let failures = 0;
for (const [id, target] of links) {
    const [file, text] = target.split("#");
    try {
        const lines = read(file).split("\n");
        if (text && !lines.some(line => line.includes(text))) {
            console.log(id, "missing", target);
            failures++;
        }
    } catch (e) {
        console.log(id, e.message);
        failures++;
    }
}
console.log(parts.length, "parts,", links.length - parts.length, "concepts,", failures, "missing");
