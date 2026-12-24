// DNA Calc from JavaScript: workbooks, formulas and Excel's worksheet functions.
import * as classes from "./classes.js";
import { open } from "./open.js";

const library = await open("./dnacalc.wasm");

/** One application: its settings, its functions and its open workbooks. */
export class Engine extends classes.Engine {
    constructor(settings) {
        super(library, settings);
    }
}
export { CellError, Cells, DnaCalcError, Unsupported, toDate, toSerial } from "./library.js";
