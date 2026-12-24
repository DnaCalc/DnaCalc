// One Excel formula from JavaScript: its value, its steps, and help for an editor.
import * as classes from "./classes.js";
import { open } from "./open.js";

const library = await open("./dnacalc_formulas.wasm");

/** The worksheet functions, and formulas of them. */
export class Formulas extends classes.Formulas {
    constructor(settings) {
        super(library, settings);
    }
}
export { CellError, Cells, DnaCalcError, toDate, toSerial } from "./library.js";
