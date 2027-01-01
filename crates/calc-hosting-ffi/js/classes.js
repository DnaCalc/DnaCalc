// Functions, formulas and workbooks over one library. index.js, formulas.js and functions.js give them their library.
import { CellError, DnaCalcError, NUMBER_OF } from "./library.js";
import { FUNCTIONS } from "./names.js";

/** Frees what a program dropped without close(). */
const dropped = new FinalizationRegistry((free) => free());

const PROCESSORS = ["default", "this", "intel", "amd"];

export class Functions {
    #open = true;
    /** @internal The handles of the open workbooks. */
    books = new Set();
    constructor(library, { locale = "en-US", now = 0, seed = 0, date1904 = false, processor = "default", excelVersion = 0 } = {}) {
        const which = PROCESSORS.indexOf(processor);
        if (which < 0) throw new DnaCalcError(`no such processor: ${processor}`);
        this.library = library;
        this.handle = library.call((call, c) => {
            const settings = call.space(40), name = call.text(locale), { view } = library;
            view.setUint32(settings, 40, true);
            view.setUint32(settings + 4, +date1904, true);
            view.setUint32(settings + 8, name, true);
            view.setFloat64(settings + 16, now, true);
            view.setBigUint64(settings + 24, BigInt(seed), true);
            view.setUint32(settings + 32, which, true);
            view.setUint32(settings + 36, excelVersion, true);
            const status = c.dna_engine_new(settings, call.out);
            if (status === 2) throw new DnaCalcError(`this library cannot calculate as the processor "${processor}" and Excel version ${excelVersion || "newest"}`);
            if (status) throw new DnaCalcError(`the settings are not valid: ${locale}`);
            return library.view.getUint32(call.out, true);
        });
        const { handle } = this;
        dropped.register(this, () => library.c.dna_engine_free(handle), this);
    }

    /** Whose last bits the answers have: "intel" or "amd" here. */
    get processor() { return PROCESSORS[this.call((_, c) => c.dna_processor(this.handle))]; }

    /** The version of Excel whose answers it gives, 2611 for one. */
    get excelVersion() { return this.call((_, c) => c.dna_excel_version(this.handle)); }

    /** @internal */
    check(status) {
        if (status) {
            const { c } = this.library, at = c.dna_last_error(this.handle);
            throw new DnaCalcError(this.library.text(at, c.dna_length(at)));
        }
    }
    /** @internal */
    call(work) {
        if (!this.#open) throw new DnaCalcError("the engine is closed");
        return this.library.call((call, c) => work(call, c));
    }
    /** @internal */
    table(name, given, options) {
        return this.call((call, c) => {
            this.check(c[`dna_${name}`](...given(call), call.out));
            return this.library.take(call.out, options);
        });
    }
    /** @internal A thing of the engine's: its handle, and the call that frees it. */
    own(thing, name, given) {
        const handle = this.call((call, c) => {
            this.check(c[`dna_${name}`](this.handle, ...given(call), call.out));
            return this.library.view.getUint32(call.out, true);
        });
        let open = true;
        const free = name.startsWith("formula") ? "dna_formula_free" : "dna_workbook_close";
        const engine = this; // the engine stays while a thing of its does
        const what = name.startsWith("formula") ? "formula" : "workbook";
        if (what === "workbook") this.books.add(handle);
        const close = () => {
            if (open && engine.#open) {
                const status = engine.library.c[free](handle);
                if (status) return status; // it is calculating, and stays open
                engine.books.delete(handle);
            }
            open = false;
        };
        dropped.register(thing, close, thing);
        return {
            get open() { return open && engine.#open; },
            get handle() {
                if (!open) throw new DnaCalcError(`the ${what} is closed`);
                return handle;
            },
            close: () => (engine.check(close()), dropped.unregister(thing)),
        };
    }

    /** Call a worksheet function by its name: `excel.fn("T.DIST", 1, 10, true)`. An argument left out is undefined. */
    fn(name, ...given) {
        while (given.length > 1 && given.at(-1) === undefined) given.pop();
        return this.table("call", (call) => [this.handle, call.text(name), call.list(given), given.length], { single: true });
    }
    list() {
        return this.table("functions", () => [this.handle]).map(([name, signature, description, fewest, most, volatile, available]) =>
            ({ name, signature, description, fewest, most, volatile, available }));
    }
    parameters(name) {
        return this.table("parameters", (call) => [this.handle, call.text(name)]).map(([name, optional, repeats, onlyCells]) =>
            ({ name, optional, repeats, onlyCells }));
    }
    close() {
        if (!this.#open) return;
        this.check(this.library.c.dna_engine_free(this.handle)); // refused from a function that a calculation calls
        this.#open = false;
        dropped.unregister(this);
    }
}
for (const name of FUNCTIONS)
    Functions.prototype[name.replaceAll(".", "_")] = function (...given) {
        return this.fn(name, ...given);
    };

const steps = (text, rows) => rows.map(([start, length, depth, value]) =>
    ({ text: text.slice(start, start + length).trim(), value, depth, start, length }));
const place = (text, part) => {
    const at = text.indexOf(part);
    if (at < 0) throw new DnaCalcError(`${JSON.stringify(part)} is not in ${JSON.stringify(text)}`);
    return at;
};

export class Formulas extends Functions {
    #defined = new Map();

    /** A formula, with the values of names it uses: `excel.formula("=PMT(rate/12, 240, -amount)", { rate: 0.09, amount: 1e5 })` */
    formula(text, names = {}) {
        const made = new Formula(this, text);
        // On a sheet with a name that no workbook is likely to have.
        const sheet = "'(values of names)'!";
        Object.entries(names).forEach(([name, value], index) => made.set(`${sheet}A${index + 1}`, value).name(name, `=${sheet}$A$${index + 1}`));
        return made;
    }
    /** `work` becomes a worksheet function. An exception in it gives #VALUE!, and `failure(name)` is that exception. */
    define(name, work) {
        const number = this.library.keep(work);
        this.call((call, c) => this.check(c.dna_define_number(this.handle, call.text(name), number)));
        this.#defined.set(name.toUpperCase(), number);
    }
    failure(name) {
        return this.library.failure(this.#defined.get(name.toUpperCase()));
    }
    complete(text, caret = text.length) {
        return this.table("complete", (call) => [this.handle, call.text(text), caret]).map(([label, kind, description, start, length]) =>
            ({ label, kind, description, start, length }));
    }
    callAt(text, caret = text.length) {
        const [found] = this.table("call_at", (call) => [this.handle, call.text(text), caret]);
        return found && { name: found[0], signature: found[1], description: found[2], argument: found[3] };
    }
    highlight(text) {
        return this.table("highlight", (call) => [this.handle, call.text(text)]).map(([start, length, role]) =>
            ({ text: text.slice(start, start + length), role, start, length }));
    }
}

/** One formula with the cells around it. */
export class Formula {
    #text;
    #own;
    constructor(engine, text) {
        this.engine = engine;
        this.#text = text;
        this.#own = engine.own(this, "formula_new", (call) => [call.text(text)]);
    }
    #table(name, given = () => [], options) {
        return this.engine.table(`formula_${name}`, (call) => [this.#own.handle, ...given(call)], options);
    }
    #do(name, given) {
        this.engine.call((call, c) => this.engine.check(c[`dna_formula_${name}`](this.#own.handle, ...given(call))));
        return this;
    }
    get text() {
        return this.#text;
    }
    set text(text) {
        this.#do("text", (call) => [call.text(text)]);
        this.#text = text;
    }
    /** Give cells their values, on any sheet: `formula.set("B1:B3", [1, 2, 3])` */
    set(address, values) {
        return this.#do("set", (call) => {
            return [call.text(address), ...call.given(values)];
        });
    }
    name(name, meaning) {
        return this.#do("name", (call) => [call.text(name), call.text(meaning)]);
    }
    place(address) {
        return this.#do("place", (call) => [call.text(address)]);
    }
    get value() {
        return this.#table("value", undefined, { single: true });
    }
    shown(format = "General") {
        return this.#table("shown", (call) => [call.text(format)], { single: true });
    }
    get problems() {
        return this.#table("problems").map(([start, length, message]) => ({ start, length, message }));
    }
    get steps() {
        return steps(this.#text, this.#table("steps"));
    }
    /** The value of a part, as F9 gives it: its text, or its place and length. */
    part(text, start = place(this.#text, text)) {
        return this.#table("part", () => [start, text.length], { single: true });
    }
    get reads() {
        return this.#table("reads").map(([area]) => area);
    }
    close() {
        this.#own.close();
    }
}

export class Engine extends Formulas {
    constructor(library, { macros = "off", ...settings } = {}) {
        super(library, settings);
        const level = ["off", "guarded", "unguarded"].indexOf(macros);
        if (level < 0) throw new DnaCalcError(`there is no macro level ${JSON.stringify(macros)}`);
        if (level) this.call((_, c) => this.check(c.dna_allow_macros(this.handle, level)));
    }
    newWorkbook() {
        return new Workbook(this, "workbook_new", () => []);
    }
    /** A workbook from the bytes of its file: .xlsx, .xlsm, .xlsb, .xls and others. */
    openWorkbook(bytes, name = "Book1.xlsx") {
        const given = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
        return new Workbook(this, "workbook_open_bytes", (call) => {
            const at = call.space(given.length), named = call.text(name);
            new Uint8Array(this.library.memory, at, given.length).set(given);
            return [named, at, given.length];
        });
    }
}

export class Workbook {
    #own;
    constructor(engine, name, given) {
        this.engine = engine;
        this.#own = engine.own(this, name, given);
    }
    /** @internal */
    table(name, given = () => [], options) {
        return this.engine.table(name, (call) => [this.#own.handle, ...given(call)], options);
    }
    #do(name, given) {
        this.engine.call((call, c) => this.engine.check(c[`dna_${name}`](this.#own.handle, ...given(call))));
        return this;
    }
    /** The value of cells, calculated. */
    get(address) {
        return this.table("get", (call) => [call.text(address)], { single: true });
    }
    /** Put a value, an array of them, or a text that starts with "=" as a formula. */
    set(address, value) {
        if (typeof value === "string" && value.startsWith("=")) return this.enter(address, value);
        return this.#do("set", (call) => {
            return [call.text(address), ...call.given(value)];
        });
    }
    /** Type a text into a cell, as a person does: "24 Dec" becomes a date. */
    enter(address, text) {
        return this.#do("enter", (call) => [call.text(address), call.text(text)]);
    }
    /** Why DNA Calc has no value for a cell. */
    why(address) {
        return this.table("why", (call) => [call.text(address)], { single: true });
    }
    calculate(everything = false) {
        return this.#do("calculate", () => [+everything]);
    }
    formula(cell) {
        return this.table("workbook_formula", (call) => [call.text(cell)], { single: true });
    }
    steps(cell) {
        return steps(this.formula(cell), this.table("workbook_steps", (call) => [call.text(cell)]));
    }
    part(cell, text, start = place(this.formula(cell), text)) {
        return this.table("workbook_part", (call) => [call.text(cell), start, text.length], { single: true });
    }
    /** The bytes of the workbook as a file. */
    save() {
        return this.engine.call((call, c) => {
            this.engine.check(c.dna_workbook_save_bytes(this.#own.handle, call.out, call.out + 4));
            const { view, memory } = this.engine.library, at = view.getUint32(call.out, true);
            return new Uint8Array(memory, at, view.getUint32(call.out + 4, true)).slice();
        });
    }
    /** Excel's object model. To ask for it makes this workbook active. What it answers keeps to the workbook that is active then:
     * hold it in a variable when a later `Activate` must last. */
    get application() {
        return new Member(this, 0n).get("Application");
    }
    /** @internal The workbook that takes a call on an object: this one, or when it is closed any other of the engine, for an
     * object such as Application outlives it. */
    get through() {
        const [other] = this.engine.books;
        return this.#own.open || other === undefined ? this.#own.handle : other;
    }
    /** @internal */
    release(number) {
        if (number && this.engine.books.size) this.engine.call((_, c) => c.dna_release(this.through, number));
    }
    close() {
        this.#own.close();
    }
}

/** An object of Excel's object model. Its members have Excel's names. */
export class Member {
    #book;
    constructor(book, number) {
        this.#book = book;
        this[NUMBER_OF] = number;
    }
    #send(name, how, given) {
        const book = this.#book;
        return book.engine.table("member", (call) => [book.through, this[NUMBER_OF], call.text(name), how, call.list(given), given.length],
            { single: true, wrap: (number) => new Member(book, number) });
    }
    get(name, ...given) {
        return this.#send(name, 0, given);
    }
    set(name, value, ...given) {
        this.#send(name, 1, [...given, value]);
        return this;
    }
    call(name, ...given) {
        return this.#send(name, 2, given);
    }
    get type() {
        const book = this.#book;
        return book.engine.table("class", () => [book.through, this[NUMBER_OF]], { single: true });
    }
    close() {
        this.#book.release(this[NUMBER_OF]);
    }
}

for (const one of [Functions, Formula, Workbook, Member])
    one.prototype[Symbol.dispose ?? Symbol.for("Symbol.dispose")] = one.prototype.close;

export { CellError };
