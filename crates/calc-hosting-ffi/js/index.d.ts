import { Answer, CellInput, Formulas, Input, Settings, Step } from "./formulas.js";
export {
    Answer, Argument, CallHere, CellError, CellInput, CellValue, Cells, Completion, DnaCalcError, Formula, FunctionInfo, Input, ParameterInfo, Piece, Problem,
    Settings, Step, toDate, toSerial,
} from "./formulas.js";

/** One application: its settings, its functions and its open workbooks. */
export class Engine extends Formulas {
    /** `macros`: whether VBA in a workbook may run. It does not, unless this says so. */
    constructor(settings?: Settings & { macros?: "off" | "guarded" | "unguarded" });
    newWorkbook(): Workbook;
    /** A workbook from the bytes of its file: .xlsx, .xlsm, .xlsb, .xls and others. */
    openWorkbook(bytes: ArrayBuffer | Uint8Array, name?: string): Workbook;
}

/** What a cell gives when its formula uses something DNA Calc cannot do yet: the one object of its kind. `why` has the reason. */
export const Unsupported: { toString(): string };

export interface Workbook {
    /** The value of cells, calculated; Unsupported for a cell that DNA Calc cannot calculate. */
    get(address: string): Answer;
    /** Put a value, an array of them, or a text that starts with "=" as a formula. */
    set(address: string, value: Input): this;
    /** Type a text into a cell, as a person does: "24 Dec" becomes a date. */
    enter(address: string, text: string): this;
    /** Why DNA Calc has no value for a cell. */
    why(address: string): Answer;
    calculate(everything?: boolean): this;
    formula(cell: string): string;
    steps(cell: string): Step[];
    part(cell: string, text: string, start?: number): Answer;
    /** The bytes of the workbook as a file. */
    save(): Uint8Array;
    /** Excel's object model. To ask for it makes this workbook active: hold it in a variable when a later `Activate` must last. */
    readonly application: Member;
    close(): void;
    [Symbol.dispose](): void;
}

/** An object of Excel's object model. Its members have Excel's names. */
export interface Member {
    get(name: string, ...given: (CellInput | Member | Input)[]): any;
    set(name: string, value: CellInput | Member | Input, ...given: (CellInput | Member | Input)[]): this;
    call(name: string, ...given: (CellInput | Member | Input)[]): any;
    /** "Range", "Worksheet", ... */
    readonly type: string;
    close(): void;
    [Symbol.dispose](): void;
}
