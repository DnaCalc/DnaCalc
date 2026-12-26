import { FunctionMethods } from "./methods.js";

/** What a cell holds: `null` is an empty cell, `undefined` an argument left out or a part that was not needed. */
export type CellValue = number | string | boolean | null | undefined | CellError;
/** An answer: one value, or rows of them. */
export type Answer = CellValue | CellValue[][];
/** What a cell can be given. A Date goes in as it reads on the clock here. */
export type CellInput = CellValue | Date | bigint;
/** One value, a column of them, or rows. */
export type Input = CellInput | ArrayLike<CellInput> | ArrayLike<ArrayLike<CellInput>>;
export type Argument = Input | Cells;

/** A call that DNA Calc refused. An error in a cell is a value, a CellError. */
export class DnaCalcError extends Error {}

/** An error as a cell holds it, such as #DIV/0!. There is one object for each, so `===` compares them. */
export class CellError {
    private constructor();
    readonly number: number;
    toString(): string;
    static of(number: number): CellError;
    static readonly NULL: CellError;
    static readonly DIV: CellError;
    static readonly VALUE: CellError;
    static readonly REF: CellError;
    static readonly NAME: CellError;
    static readonly NUM: CellError;
    static readonly NA: CellError;
}

/** Values that go to a function in cells. Other arrays do so only where a parameter takes nothing else. */
export class Cells {
    constructor(values: Input);
}

/** The Date that shows here what a cell with this serial number shows. */
export function toDate(serial: number): Date;
/** The serial number of a date and time, as it reads on the clock here. */
export function toSerial(date: Date): number;

export interface Settings {
    /** The region, for TEXT, VALUE and typed entries. The default is "en-US". */
    locale?: string;
    /** A fixed date and time for NOW and TODAY, as a serial number: see toSerial. */
    now?: number;
    /** A fixed start for RAND. */
    seed?: number | bigint;
    /** Dates count from 1904. */
    date1904?: boolean;
    /** Whose processor's last bits the answers have: a model of Intel's (very close, not exact) or of AMD's, the default.
     * "this", the machine's own, is not available in WebAssembly. */
    processor?: "default" | "intel" | "amd";
    /** The version of Excel whose answers it gives, by Microsoft's name for it: 2611. The default is the newest known. */
    excelVersion?: number;
}
export interface FunctionInfo { name: string; signature: string; description: string; fewest: number; most: number; volatile: boolean; available: boolean }
export interface ParameterInfo { name: string; optional: boolean; repeats: boolean; onlyCells: boolean }
export interface Place { start: number; length: number }
export interface Step extends Place { text: string; value: Answer; depth: number }
export interface Problem extends Place { message: string }
export interface Completion extends Place { label: string; kind: string; description: string }
export interface Piece extends Place { text: string; role: string }
export interface CallHere { name: string; signature: string; description: string; argument: number }

/** Excel's worksheet functions, each a method, and formulas of them. */
export class Formulas {
    constructor(settings?: Settings);
    readonly processor: "intel" | "amd";
    readonly excelVersion: number;
    /** Call a worksheet function by its name. */
    fn(name: string, ...given: Argument[]): Answer;
    list(): FunctionInfo[];
    parameters(name: string): ParameterInfo[];
    /** A formula, with the values of names it uses. */
    formula(text: string, names?: Record<string, CellInput>): Formula;
    /** `work` becomes a worksheet function. An exception in it gives #VALUE!, and `failure(name)` is that exception. */
    define(name: string, work: (...given: any[]) => Input): void;
    failure(name: string): unknown;
    /** What the name at the caret can become. */
    complete(text: string, caret?: number): Completion[];
    /** The call around the caret. */
    callAt(text: string, caret?: number): CallHere | undefined;
    /** The text in pieces, for colouring. */
    highlight(text: string): Piece[];
    close(): void;
    [Symbol.dispose](): void;
}
export interface Formulas extends FunctionMethods {}

/** One formula with the cells around it. */
export interface Formula {
    text: string;
    /** Give cells their values, on any sheet. */
    set(address: string, values: Input): this;
    name(name: string, meaning: string): this;
    /** The cell it stands in, for ROW() and @. */
    place(address: string): this;
    readonly value: Answer;
    shown(format?: string): string | string[][];
    readonly problems: Problem[];
    /** Each part with its value, in the order of the work. */
    readonly steps: Step[];
    /** The value of one part, as F9 gives it. */
    part(text: string, start?: number): Answer;
    /** The cells it read. */
    readonly reads: string[];
    close(): void;
    [Symbol.dispose](): void;
}
