// The C library as WebAssembly: its functions, and values to and from JavaScript.
// Text is UTF-16 on both sides, so it is copied and never converted.

const [EMPTY, NUMBER, TEXT, BOOL, ERROR, ARRAY, MISSING, INTEGER, DATE, CURRENCY, OBJECT, RANGE] = Array(12).keys();
const DAY = 86_400_000, DAY_0 = Date.UTC(1899, 11, 30);
const ERRORS = {
    2000: "#NULL!", 2007: "#DIV/0!", 2015: "#VALUE!", 2023: "#REF!", 2029: "#NAME?", 2036: "#NUM!", 2042: "#N/A",
    2043: "#GETTING_DATA", 2045: "#SPILL!", 2046: "#CONNECT!", 2047: "#BLOCKED!", 2049: "#FIELD!", 2050: "#CALC!", 2051: "#BUSY!",
};

/** A call that DNA Calc refused. An error in a cell is a value, a CellError. */
export class DnaCalcError extends Error {
    name = "DnaCalcError";
}

/** An error as a cell holds it, such as #DIV/0!. There is one object for each, so `===` compares them. */
export class CellError {
    static #made = new Map();
    static of(number) {
        if (!this.#made.has(number)) this.#made.set(number, Object.freeze(new CellError(number)));
        return this.#made.get(number);
    }
    constructor(number) {
        this.number = number;
    }
    toString() {
        return ERRORS[this.number] ?? `error ${this.number}`;
    }
    toJSON() {
        return this.toString();
    }
}
for (const [name, number] of Object.entries({ NULL: 2000, DIV: 2007, VALUE: 2015, REF: 2023, NAME: 2029, NUM: 2036, NA: 2042 }))
    CellError[name] = CellError.of(number);

/** Values that go to a function in cells. Other arrays do so only where a parameter takes nothing else. */
export class Cells {
    constructor(values) {
        this.values = values;
    }
}

/** The days from 30 December 1899 to a date and time, by the clock on the wall. */
function daysTo(date) {
    return (Date.UTC(date.getFullYear(), date.getMonth(), date.getDate(), date.getHours(), date.getMinutes(), date.getSeconds(),
        date.getMilliseconds()) - DAY_0) / DAY;
}

/** The serial number of a date and time, by the clock on the wall: what the Date shows here, a cell shows. */
export function toSerial(date) {
    const days = daysTo(date);
    return days >= 2 && days < 61 ? days - 1 : days; // Excel's calendar has a 29 February 1900
}

/** The Date that shows here what a cell with this serial number shows. */
export function toDate(serial) {
    if (serial >= 1 && serial < 60) serial += 1;
    const at = new Date(Math.round(serial * DAY) + DAY_0);
    return new Date(at.getUTCFullYear(), at.getUTCMonth(), at.getUTCDate(), at.getUTCHours(), at.getUTCMinutes(), at.getUTCSeconds(),
        at.getUTCMilliseconds());
}

/** Rows of values. A flat array is one column. */
function rowsOf(values) {
    const rows = Array.from(values, (row) => (isArray(row) ? Array.from(row) : [row]));
    if (!rows.length || !rows[0].length || rows.some((row) => row.length !== rows[0].length))
        throw new DnaCalcError("each row needs the same number of values, and at least one");
    return rows;
}

/** An array, or an object with entries and a length, which is what `ArrayLike` in the types allows. */
const isArray = (value) => Array.isArray(value) || ArrayBuffer.isView(value)
    || (typeof value === "object" && value !== null && value[NUMBER_OF] === undefined && Number.isInteger(value.length) && value.length >= 0);

/** The memory of one call: what is given goes in, and is freed after it. */
class Call {
    #held = [];
    constructor(library) {
        this.library = library;
        this.out = this.space(16);
    }
    space(size) {
        const at = this.library.c.dna_memory(size);
        this.#held.push([at, size]);
        return at;
    }
    /** A name, address or formula, which ends at a zero. */
    text(text) {
        text = String(text);
        if (text.includes("\0")) throw new DnaCalcError(`a zero character in ${JSON.stringify(text)}`);
        const at = this.units(text + "\0");
        return at;
    }
    units(text) {
        const at = this.space(2 * text.length), units = new Uint16Array(this.library.memory, at, text.length);
        for (let i = 0; i < text.length; i++) units[i] = text.charCodeAt(i);
        return at;
    }
    /** Values as C has them, with the shape of an array. */
    cells(values) {
        const rows = rowsOf(isArray(values) ? values : [values]), columns = rows[0].length;
        const at = this.space(16 * rows.length * columns);
        let next = at;
        for (const row of rows) for (const value of row) this.value(next, value), (next += 16);
        return { at, rows: rows.length, columns, count: rows.length * columns };
    }
    list(values) {
        const at = this.space(16 * values.length);
        Array.from(values).forEach((value, index) => this.value(at + 16 * index, value));
        return at;
    }
    /** What `set` gives cells. An array of rows keeps its shape, which the cells must have; a flat one fills a row or a column. */
    given(value) {
        const flat = isArray(value) && !Array.from(value).some(isArray);
        if (flat && !value.length) throw new DnaCalcError("there are no values");
        const values = flat ? value : [value];
        return [this.list(values), values.length];
    }
    value(at, value) {
        const put = (kind, length = 0) => {
            const { view } = this.library;
            view.setUint32(at, kind, true);
            view.setUint32(at + 4, length, true);
            view.setBigUint64(at + 8, 0n, true);
            return view;
        };
        if (typeof value === "number") put(NUMBER).setFloat64(at + 8, value, true);
        else if (typeof value === "string") {
            const text = this.units(value);
            put(TEXT, value.length).setUint32(at + 8, text, true);
        } else if (value === null) put(EMPTY);
        else if (value === undefined) put(MISSING);
        else if (typeof value === "boolean") put(BOOL).setUint32(at + 8, +value, true);
        else if (typeof value === "bigint") {
            if (!Number.isSafeInteger(Number(value))) throw new DnaCalcError(`${value} has more digits than a cell holds`);
            put(NUMBER).setFloat64(at + 8, Number(value), true);
        } else if (value instanceof CellError) put(ERROR).setUint32(at + 8, value.number, true);
        else if (value instanceof Date) {
            if (Number.isNaN(value.getTime())) throw new DnaCalcError("a Date that is no date");
            put(DATE).setFloat64(at + 8, daysTo(value), true);
        } else if (value instanceof Cells || isArray(value)) {
            const { at: cells, rows, columns } = this.cells(value instanceof Cells ? value.values : value), table = this.space(12);
            const view = put(value instanceof Cells ? RANGE : ARRAY);
            view.setUint32(table, rows, true), view.setUint32(table + 4, columns, true), view.setUint32(table + 8, cells, true);
            view.setUint32(at + 8, table, true);
        } else if (value[NUMBER_OF] !== undefined) put(OBJECT).setBigUint64(at + 8, value[NUMBER_OF], true);
        else throw new DnaCalcError(`a cell cannot hold ${Object.prototype.toString.call(value)}`);
    }
    free() {
        for (const [at, size] of this.#held) this.library.c.dna_memory_free(at, size);
    }
}

/** What a cell gives when its formula uses something DNA Calc cannot do yet: the one object of its kind. */
export const Unsupported = Object.freeze({ toString: () => "unsupported" });

/** On an object of Excel's object model: its number in the library. */
export const NUMBER_OF = Symbol("number");

/** One of the three libraries, at work. */
export class Library {
    #functions = [];
    #view;
    #fault;

    /** `source`: the bytes of the .wasm file, a compiled WebAssembly.Module, or a Response. */
    static async load(source) {
        const made = new Library();
        const imports = {
            dnacalc: {
                dna_clock: () => toSerial(new Date()),
                dna_fault: (at, length) => (made.#fault = new TextDecoder().decode(new Uint8Array(made.memory, at, length))),
                dna_run: (number, call, given, count) => made.#run(made.#functions[number], call, given, count),
            },
        };
        const isModule = source instanceof WebAssembly.Module;
        const module = isModule ? source : await WebAssembly.compile(await (source.arrayBuffer?.() ?? source));
        made.c = (await WebAssembly.instantiate(module, imports)).exports;
        return made;
    }

    get memory() {
        return this.c.memory.buffer;
    }
    get view() {
        const { memory } = this;
        if (this.#view?.buffer !== memory) this.#view = new DataView(memory); // the memory grew
        return this.#view;
    }

    /** Make a call with the memory it needs. */
    call(work) {
        if (this.#fault) throw new DnaCalcError(`DNA Calc stopped after a fault: ${this.#fault}`);
        const call = new Call(this);
        try {
            const done = work(call, this.c);
            call.free();
            return done;
        } catch (why) {
            if (this.#fault) throw new DnaCalcError(`a fault in DNA Calc: ${this.#fault}`, { cause: why });
            call.free();
            throw why;
        }
    }

    text(at, length) {
        const units = new Uint16Array(this.memory, at, length);
        let text = "";
        for (let i = 0; i < length; i += 8192) text += String.fromCharCode(...units.subarray(i, i + 8192));
        return text;
    }

    value(at, wrap) {
        const { view } = this, kind = view.getUint16(at, true), length = view.getUint32(at + 4, true);
        switch (kind) {
            case NUMBER: case DATE: return view.getFloat64(at + 8, true);
            case EMPTY: return view.getUint16(at + 2, true) === 4 ? Unsupported : null;
            case TEXT: return this.text(view.getUint32(at + 8, true), length);
            case BOOL: return view.getUint32(at + 8, true) !== 0;
            case ERROR: return CellError.of(view.getUint32(at + 8, true));
            case ARRAY: case RANGE: return this.rows(view.getUint32(at + 8, true), wrap);
            case INTEGER: return Number(view.getBigInt64(at + 8, true));
            case CURRENCY: return Number(view.getBigInt64(at + 8, true)) / 10_000;
            case OBJECT: return wrap(view.getBigUint64(at + 8, true));
            default: return undefined;
        }
    }

    rows(table, wrap) {
        const { view } = this, columns = view.getUint32(table + 4, true), cells = view.getUint32(table + 8, true);
        return Array.from({ length: view.getUint32(table, true) }, (_, row) =>
            Array.from({ length: columns }, (_, column) => this.value(cells + 16 * (row * columns + column), wrap)));
    }

    /** The answer whose address stands at `out`: its rows, or with `single` one value for a table of one cell. */
    take(out, { wrap, single = false } = {}) {
        const table = this.view.getUint32(out, true);
        try {
            const rows = this.rows(table, wrap);
            return single && rows.length === 1 && rows[0].length === 1 ? rows[0][0] : rows;
        } finally {
            this.c.dna_free(table);
        }
    }

    keep(work) {
        return this.#functions.push({ work }) - 1;
    }
    #run(held, call, given, count) {
        const answer = new Call(this);
        try {
            const at = answer.space(16);
            let value;
            try {
                value = held.work(...Array.from({ length: count }, (_, index) => this.value(given + 16 * index)));
                if (typeof value?.then === "function") throw new DnaCalcError("an async function has no answer in time for the calculation");
                answer.value(at, value === undefined ? null : value);
            } catch (why) {
                held.failure = why;
                answer.value(at, CellError.VALUE);
            }
            this.c.dna_answer(call, at);
        } finally {
            answer.free();
        }
    }
    failure(number) {
        return this.#functions[number].failure;
    }
}
