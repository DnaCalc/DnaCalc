// Reads one of the .wasm files that lie beside this one, in a browser, Node, Deno or Bun.
import { Library } from "./library.js";

export async function open(file) {
    const at = new URL(file, import.meta.url);
    if (at.protocol !== "file:") return Library.load(await fetch(at));
    const { readFile } = await import("node:fs/promises");
    return Library.load(await readFile(at));
}
