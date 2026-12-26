// The C API of one add-in compiled to WebAssembly, inside its own Worker (browser_worker.js evaluates this).
// `bytes` is the add-in's one module, or a .NET add-in's files (`startDotnet`); for those the answer is a promise.
// It owns the add-in's memory: XLOPER12 operands (32 bytes, `xltype` at 24, 32-bit pointers) are read and
// written here, and everything crosses to the host as little-endian bytes.
//
// Requests: 0 and a name asks whether the add-in exports it (u8). 1 and a name calls a lifecycle export:
// u8 0 when there is none, else 1 and its i32. 2 calls a function: its export's name, u32 count and the type
// codes with the result's first, then one value per argument; the reply is a value. A name is u32 length and
// UTF-16 units. `ask` carries one Excel12 call to the host: i32 function, u8 whether it wants the result, u32
// count, values; the answer is i32 status, u8 whether a value follows, the value.
// An asynchronous function has the result code `>` and an argument `X`, a number value: its request. The reply
// says nothing; the function's value goes to `settle` with that number when the add-in calls xlAsyncReturn.
//
// Values: 0 number f64, 1 boolean u8, 2 nil, 3 text as a name, 4 error i32 (the C API's number), 5 array
// (u32 rows, u32 columns, cells), 6 missing, 7 reference (u32 sheet, u32 count, then first row, last row, first
// column and last column of each area, from 0), 8 integer i32, 9 sheet identity u32, 10 one area on the
// calling sheet.
(bytes, ask, settle) => {
    "use strict";
    const NUM = 1, STR = 2, BOOL = 4, REF = 8, ERR = 16, MULTI = 64, MISSING = 128, NIL = 256, SREF = 1024, INT = 2048,
        BIG_DATA = STR | INT;
    const XL_FREE = 0x1000, DLL_FREE = 0x4000, KIND = 0xfff;
    const SUCCESS = 0, INV_COUNT = 4, INV_XLOPER = 8, FAILED = 32, INV_ASYNC = 256;
    const FN_FREE = 0x4000, FN_GET_INST_PTR = 16403, FN_ASYNC_RETURN = 16400;
    const MAX_TEXT = 32767, MAX_CELLS = 1048576;
    let wasm, view;
    // Growing the memory detaches the old buffer.
    const at = () => (view && view.buffer === wasm.memory.buffer) ? view : (view = new DataView(wasm.memory.buffer));
    const alloc = size => {
        const p = wasm.DnaCalcAlloc(size) >>> 0;
        if (!p) throw new RangeError("the add-in is out of memory");
        return p;
    };
    // Every callback result the add-in holds, with the blocks it points to, until xlFree.
    const held = new Map();
    const release = blocks => { for (const p of blocks) wasm.DnaCalcFree(p); };

    // ---- bytes to and from the host
    class Out {
        constructor() { this.b = new Uint8Array(256); this.v = new DataView(this.b.buffer); this.n = 0; }
        room(k) {
            if (this.n + k <= this.b.length) return;
            const b = new Uint8Array(Math.max(this.b.length * 2, this.n + k));
            b.set(this.b);
            this.b = b;
            this.v = new DataView(b.buffer);
        }
        u8(x) { this.room(1); this.v.setUint8(this.n++, x); }
        u32(x) { this.room(4); this.v.setUint32(this.n, x, true); this.n += 4; }
        i32(x) { this.room(4); this.v.setInt32(this.n, x, true); this.n += 4; }
        f64(x) { this.room(8); this.v.setFloat64(this.n, x, true); this.n += 8; }
        raw(source) { this.room(source.length); this.b.set(source, this.n); this.n += source.length; }
        done() { return this.b.subarray(0, this.n); }
    }
    class In {
        constructor(b) { this.b = b; this.v = new DataView(b.buffer, b.byteOffset, b.byteLength); this.n = 0; }
        u8() { return this.v.getUint8(this.n++); }
        u32() { this.n += 4; return this.v.getUint32(this.n - 4, true); }
        i32() { this.n += 4; return this.v.getInt32(this.n - 4, true); }
        f64() { this.n += 8; return this.v.getFloat64(this.n - 8, true); }
        raw(k) { this.n += k; return this.b.subarray(this.n - k, this.n); }
        name() {
            let text = "";
            for (let k = this.u32(); k > 0; --k) { text += String.fromCharCode(this.v.getUint16(this.n, true)); this.n += 2; }
            return text;
        }
    }

    // ---- operands to bytes
    const readOper = (out, p, budget) => {
        if (!p) { out.u8(4); out.i32(36); return; }
        if (--budget.left < 0) throw new RangeError("an operand exceeds the conversion limit");
        const d = at(), kind = d.getUint32(p + 24, true) & KIND;
        switch (kind) {
            case NUM: {
                const n = d.getFloat64(p, true);
                if (Number.isFinite(n)) { out.u8(0); out.f64(n); } else { out.u8(4); out.i32(36); }
                return;
            }
            case INT: out.u8(8); out.i32(d.getInt32(p, true)); return;
            case BOOL: out.u8(1); out.u8(d.getInt32(p, true) ? 1 : 0); return;
            case NIL: out.u8(2); return;
            case MISSING: out.u8(6); return;
            case ERR: out.u8(4); out.i32(d.getInt32(p, true)); return;
            case STR: {
                const s = d.getUint32(p, true);
                if (!s) throw new TypeError("a null string operand");
                const n = d.getUint16(s, true);
                text(out, s + 2, n);
                return;
            }
            case MULTI: {
                const cells = d.getUint32(p, true), rows = d.getInt32(p + 4, true), columns = d.getInt32(p + 8, true);
                if (!cells || rows < 1 || columns < 1 || rows * columns > budget.left) throw new RangeError("an invalid or oversized array operand");
                if (budget.nested) throw new TypeError("an array operand inside an array");
                out.u8(5); out.u32(rows); out.u32(columns);
                const inner = { left: budget.left, nested: true };
                for (let i = 0; i < rows * columns; ++i) readOper(out, cells + 32 * i, inner);
                budget.left = inner.left;
                return;
            }
            case REF: {
                const table = d.getUint32(p, true), sheet = d.getUint32(p + 4, true);
                if (budget.nested) throw new TypeError("a reference operand inside an array");
                if (!table) { out.u8(9); out.u32(sheet); return; }
                const count = d.getUint16(table, true);
                if (!count) throw new RangeError("an empty reference operand");
                out.u8(7); out.u32(sheet); out.u32(count);
                for (let i = 0; i < 4 * count; ++i) out.i32(at().getInt32(table + 4 + 4 * i, true));
                return;
            }
            case SREF: {
                const count = d.getUint16(p, true);
                if (budget.nested || count > 1) throw new TypeError("an invalid single-sheet reference operand");
                // Without a cell it still means the current sheet: xlSheetNm answers it.
                if (!count) { out.u8(11); return; }
                out.u8(10);
                for (let i = 0; i < 4; ++i) out.i32(d.getInt32(p + 4 + 4 * i, true));
                return;
            }
            default: throw new TypeError("operand type 0x" + kind.toString(16) + " has no worksheet value");
        }
    };
    const text = (out, from, n) => {
        if (n > MAX_TEXT) throw new RangeError("a string longer than 32767 characters");
        out.u8(3); out.u32(n);
        out.raw(new Uint8Array(wasm.memory.buffer, from, 2 * n));
    };
    const wide = p => { const d = at(); let n = 0; while (n <= MAX_TEXT && d.getUint16(p + 2 * n, true)) ++n; return n; };

    // ---- bytes to operands; `blocks` collects what was allocated
    // A string the add-in changes in place has room for the longest one.
    const writeText = (s, blocks, counted, roomy) => {
        const n = s.u32(), units = s.raw(2 * n), p = alloc(roomy ? 2 * MAX_TEXT + 2 : 2 * n + 2);
        blocks.push(p);
        const memory = new Uint8Array(wasm.memory.buffer);
        if (counted) at().setUint16(p, n, true); else at().setUint16(p + 2 * n, 0, true);
        memory.set(units, p + (counted ? 2 : 0));
        return p;
    };
    const writeOper = (s, p, blocks) => {
        const put = (kind, value) => { value && value(at()); at().setUint32(p + 24, kind, true); };
        const tag = s.u8();
        switch (tag) {
            case 0: { const n = s.f64(); return put(NUM, d => d.setFloat64(p, n, true)); }
            case 1: { const b = s.u8(); return put(BOOL, d => d.setInt32(p, b, true)); }
            case 2: return put(NIL);
            case 3: { const q = writeText(s, blocks, true); return put(STR, d => d.setUint32(p, q, true)); }
            case 4: { const n = s.i32(); return put(ERR, d => d.setInt32(p, n, true)); }
            case 5: {
                const rows = s.u32(), columns = s.u32(), cells = alloc(32 * rows * columns);
                blocks.push(cells);
                new Uint8Array(wasm.memory.buffer, cells, 32 * rows * columns).fill(0);
                for (let i = 0; i < rows * columns; ++i) writeOper(s, cells + 32 * i, blocks);
                return put(MULTI, d => { d.setUint32(p, cells, true); d.setInt32(p + 4, rows, true); d.setInt32(p + 8, columns, true); });
            }
            case 6: return put(MISSING);
            case 7: {
                const sheet = s.u32(), count = s.u32(), table = alloc(4 + 16 * count);
                blocks.push(table);
                at().setUint32(table, count, true);
                for (let i = 0; i < 4 * count; ++i) at().setInt32(table + 4 + 4 * i, s.i32(), true);
                return put(REF, d => { d.setUint32(p, table, true); d.setUint32(p + 4, sheet, true); });
            }
            case 8: { const n = s.i32(); return put(INT, d => d.setInt32(p, n, true)); }
            case 9: { const sheet = s.u32(); return put(REF, d => { d.setUint32(p, 0, true); d.setUint32(p + 4, sheet, true); }); }
            case 10: {
                for (let i = 0; i < 4; ++i) at().setInt32(p + 4 + 4 * i, s.i32(), true);
                return put(SREF, d => d.setUint16(p, 1, true));
            }
            default: throw new TypeError("unknown wire value " + tag);
        }
    };

    // ---- Excel12
    const freeOperand = p => {
        const key = at().getUint32(p, true), kind = at().getUint32(p + 24, true) & KIND;
        if (kind === STR || kind === MULTI || kind === REF) {
            const blocks = held.get(key);
            if (blocks) { held.delete(key); release(blocks); }
            at().setUint32(p, 0, true);
        }
        at().setUint32(p + 24, MISSING, true);
    };
    // The first thing in a callback that has no meaning. The add-in sees a failed call, and what it was asked
    // for fails too, whatever it makes of that.
    let fault = null;
    // xlAutoFree12 is running: Excel ends when it calls anything but xlFree.
    let freeing = false;
    // How many entries into the add-in are running. Between them the host does not listen, and an add-in whose
    // runtime works on its own then can only return asynchronous results.
    let entered = 0;
    // The asynchronous calls that have not returned.
    const waiting = new Map();
    // One result, or an array of handles with an array of results.
    const asyncReturn = (handle, value) => {
        const many = p => {
            const d = at();
            if ((d.getUint32(p + 24, true) & KIND) !== MULTI) return null;
            const cells = d.getUint32(p, true), rows = d.getInt32(p + 4, true), columns = d.getInt32(p + 8, true);
            if (!cells || rows < 1 || columns < 1 || rows * columns > MAX_CELLS) return [];
            return Array.from({ length: rows * columns }, (_, i) => cells + 32 * i);
        };
        const handles = many(handle) ?? [handle], values = many(handle) ? many(value) : [value];
        if (!handles.length || !values || values.length !== handles.length) return INV_XLOPER;
        if (handles.some(p => (at().getUint32(p + 24, true) & KIND) !== BIG_DATA)) return INV_ASYNC;
        handles.forEach((p, i) => {
            const handle = at().getUint32(p, true), request = waiting.get(handle), out = new Out();
            // A second result for one handle, or one that comes too late, is taken and dropped, as in Excel.
            if (!waiting.delete(handle)) return;
            try { readOper(out, values[i], { left: MAX_CELLS }); } catch (_) { out.n = 0; out.u8(4); out.i32(15); }
            settle(request, out.done());
        });
        if (at().getUint32(value + 24, true) & DLL_FREE) {
            if (!wasm.xlAutoFree12) throw new Error("a result with xlbitDLLFree needs an xlAutoFree12");
            freeing = true;
            try { enter("xlAutoFree12", [value]); } finally { freeing = false; }
        }
        return SUCCESS;
    };
    const excel12 = (fn, count, opers, result) => {
        try {
            if (count < 0 || count > 255) return INV_COUNT;
            const args = [];
            for (let i = 0; i < count; ++i) {
                const p = opers ? at().getUint32(opers + 4 * i, true) : 0;
                if (!p) return INV_XLOPER;
                args.push(p);
            }
            if (fn === FN_FREE) { args.forEach(freeOperand); return SUCCESS; }
            if (freeing) throw new Error("xlAutoFree12 called the host");
            if (fn === FN_ASYNC_RETURN) {
                if (count !== 2) return INV_COUNT;
                const status = asyncReturn(args[0], args[1]);
                if (result) at().setUint32(result + 24, NIL, true);
                return status;
            }
            if (!entered) return FAILED;
            if (fn === FN_GET_INST_PTR) throw new Error("a page has no instance handle");
            const out = new Out();
            out.i32(fn); out.u8(result ? 1 : 0); out.u32(count);
            for (const p of args) readOper(out, p, { left: MAX_CELLS });
            const answer = new In(ask(out.done())), status = answer.i32();
            if (result && answer.u8()) {
                const blocks = [];
                writeOper(answer, result, blocks);
                // An operand's own pointer names it for xlFree.
                if (blocks.length) held.set(at().getUint32(result, true), blocks);
            }
            return status;
        } catch (e) {
            fault ??= e;
            return FAILED;
        }
    };

    // ---- an add-in compiled to one WebAssembly module
    const startModule = () => {
        const module = new WebAssembly.Module(bytes);
        const imports = {};
        // What the C library asks of its system: a clock, random numbers and an output nobody reads.
        const system = {
            emscripten_notify_memory_growth: () => {},
            proc_exit: code => { throw new Error("the add-in ended itself with code " + code); },
            clock_time_get: (_, __, p) => { at().setBigUint64(p, BigInt(Math.round(Date.now() * 1e6)), true); return 0; },
            random_get: (p, n) => {
                for (let i = 0; i < n; i += 65536) crypto.getRandomValues(new Uint8Array(wasm.memory.buffer, p + i, Math.min(65536, n - i)));
                return 0;
            },
            environ_sizes_get: (a, b) => { at().setUint32(a, 0, true); at().setUint32(b, 0, true); return 0; },
            environ_get: () => 0, args_get: () => 0,
            args_sizes_get: (a, b) => { at().setUint32(a, 0, true); at().setUint32(b, 0, true); return 0; },
            fd_write: (_, list, n, p) => {
                let total = 0;
                for (let i = 0; i < n; ++i) total += at().getUint32(list + 8 * i + 4, true);
                at().setUint32(p, total, true);
                return 0;
            },
            fd_close: () => 8, fd_seek: () => 8, fd_read: () => 8, fd_fdstat_get: () => 8,
        };
        for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) {
            if (kind !== "function") throw new Error("the add-in imports the " + kind + " " + from + "." + name + "; build it as one self-contained module");
            const known = from === "dnacalc" ? (name === "MdCallBack12" ? excel12 : undefined) : system[name];
            (imports[from] ??= {})[name] = known ?? (() => { throw new Error("the add-in calls " + name + ", which a page does not have"); });
        }
        wasm = new WebAssembly.Instance(module, imports).exports;
        if (!wasm.memory || !wasm.DnaCalcAlloc || !wasm.DnaCalcFree) throw new Error("this is not a DNA Calc add-in: compile it together with xlcall.c");
        wasm._initialize?.();
    };

    // ---- a .NET add-in with its runtime, as files: u32 count, then each one's name and u32 length and bytes
    // `addin.dna` and the other files beside `_framework/` are the add-in's resources. Its loader gives the
    // exports an .xll has, and its operands are the same structures in the runtime's memory.
    const startDotnet = async () => {
        const s = new In(bytes), files = new Map();
        for (let n = s.u32(); n > 0; --n) { const name = s.name(); files.set(name, s.raw(s.u32())); }
        const part = name => {
            const content = files.get("_framework/" + name);
            if (!content) throw new Error("the add-in's file has no _framework/" + name);
            return content;
        };
        // The runtime's scripts work out the other files' addresses from their own, which a blob's cannot serve
        // for. Nothing is fetched from this one.
        const home = JSON.stringify("https://addin.invalid/_framework/");
        const script = name => URL.createObjectURL(new Blob([new TextDecoder().decode(part(name)).replaceAll("import.meta.url", home)],
            { type: "text/javascript" }));
        const none = () => Promise.reject(new TypeError("an add-in has no network"));
        for (const [name, value] of [["location", { href: "https://addin.invalid/", origin: "https://addin.invalid", search: "" }],
            ["navigator", { userAgent: "", language: "en-US", languages: ["en-US"], hardwareConcurrency: 1 }], ["fetch", none], ["importScripts", () => {}]]) {
            if (!(name in globalThis)) Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
        }
        const { dotnet } = await import(script("dotnet.js"));
        const runtime = await dotnet.withResourceLoader((type, name) =>
            name.endsWith(".js") ? script(name) : Promise.resolve(new Response(part(name), {
                headers: { "content-type": name.endsWith(".wasm") ? "application/wasm" : "application/octet-stream" },
            }))).create();
        runtime.setModuleImports("ExcelDna", { excel12 });
        const addin = (await runtime.getAssemblyExports("ExcelDna.Loader.dll")).ExcelDna?.Loader?.BrowserAddIn;
        if (!addin) throw new Error("the add-in's Excel-DNA loader is not one for a browser");
        for (const [name, content] of files) {
            if (!name.startsWith("_framework/")) addin.AddResource(name === "addin.dna" ? "__MAIN__" : name, content);
        }
        const fixed = {
            memory: { get buffer() { return runtime.localHeapViewU8().buffer; } },
            DnaCalcAlloc: size => runtime.Module._malloc(size), DnaCalcFree: p => runtime.Module._free(p),
            xlAutoOpen: addin.AutoOpen, xlAutoClose: addin.AutoClose, xlAutoFree12: addin.AutoFree, xlAutoRemove: () => 1,
            RegistrationInfo: addin.RegistrationInfo,
        };
        const procedures = [];
        const procedure = n => procedures[n] ??= (...args) => {
            const p = args.length ? alloc(4 * args.length) : 0;
            try {
                args.forEach((arg, i) => at().setUint32(p + 4 * i, arg, true));
                return addin.Call(n, args.length, p);
            } finally { if (p) wasm.DnaCalcFree(p); }
        };
        wasm = new Proxy(fixed, {
            get: (known, name) => {
                if (name in known) return known[name];
                const n = /^f(\d+)$/.exec(name);
                return n && +n[1] < addin.Procedures() ? procedure(+n[1]) : undefined;
            },
        });
    };

    // ---- entering the add-in
    // What a trap leaves behind is anyone's guess, so nothing runs after one.
    let broken = null;
    const enter = (name, args) => {
        if (broken) throw broken;
        ++entered;
        try { return wasm[name](...args); } catch (e) {
            broken = new Error("the add-in stopped working: " + (e && e.message));
            const out = new Out();
            out.u8(4); out.i32(15);
            for (const request of waiting.values()) settle(request, out.done());
            waiting.clear();
            throw broken;
        } finally { --entered; }
    };
    const finishResult = (out, p) => {
        if (!p) { readOper(out, 0, { left: 1 }); return; }
        const flags = at().getUint32(p + 24, true);
        try { readOper(out, p, { left: MAX_CELLS }); } finally {
            if (flags & DLL_FREE) {
                if (!wasm.xlAutoFree12) throw new Error("a result with xlbitDLLFree needs an xlAutoFree12");
                freeing = true;
                try { enter("xlAutoFree12", [p]); } finally { freeing = false; }
            } else if (flags & XL_FREE) freeOperand(p);
        }
    };
    // `codes[0]` is the result's type code and the rest the arguments', as `xlfRegister` spells them. The host
    // has converted each argument to its type.
    const argument = (code, s, blocks) => {
        const cell = (size, write) => { const p = alloc(size); blocks.push(p); write(at(), p); return p; };
        switch (code) {
            case "B": { s.u8(); return s.f64(); }
            case "A": { s.u8(); return s.u8(); }
            case "H": case "I": case "J": { s.u8(); return Math.trunc(s.f64()); }
            case "E": { s.u8(); const n = s.f64(); return cell(8, (d, p) => d.setFloat64(p, n, true)); }
            case "L": { s.u8(); const b = s.u8(); return cell(2, (d, p) => d.setInt16(p, b, true)); }
            case "M": { s.u8(); const n = s.f64(); return cell(2, (d, p) => d.setInt16(p, n, true)); }
            case "N": { s.u8(); const n = s.f64(); return cell(4, (d, p) => d.setInt32(p, n, true)); }
            case "C%": case "F%": { s.u8(); return writeText(s, blocks, false, code === "F%"); }
            case "D%": case "G%": { s.u8(); return writeText(s, blocks, true, code === "G%"); }
            case "K%": {
                const array = s.u8() === 5, rows = array ? s.u32() : 1, columns = array ? s.u32() : 1;
                if (!array) s.n -= 1;
                return cell(8 + 8 * rows * columns, (d, p) => {
                    d.setInt32(p, rows, true); d.setInt32(p + 4, columns, true);
                    for (let i = 0; i < rows * columns; ++i) { s.u8(); d.setFloat64(p + 8 + 8 * i, s.f64(), true); }
                });
            }
            case "X": {
                s.u8();
                const request = s.f64();
                // The handle has 32 bits of the number.
                waiting.set(request % 2 ** 32, request);
                return cell(32, (d, p) => { d.setUint32(p, request, true); d.setUint32(p + 4, 4, true); d.setUint32(p + 24, BIG_DATA, true); });
            }
            default: return cell(32, (d, p) => { new Uint8Array(wasm.memory.buffer, p, 32).fill(0); writeOper(s, p, blocks); });
        }
    };
    const result = (code, r, out) => {
        const d = at();
        const number = n => Number.isFinite(n) ? (out.u8(0), out.f64(n)) : (out.u8(4), out.i32(36));
        switch (code) {
            case ">": return;
            case "B": return number(r);
            case "A": out.u8(1); return out.u8(r & 0xffff ? 1 : 0);
            case "H": return number(r & 0xffff);
            case "I": return number((r << 16) >> 16);
            case "J": return number(r | 0);
            case "Q": case "U": return finishResult(out, r >>> 0);
        }
        r >>>= 0;
        if (!r) { out.u8(4); return out.i32(36); }
        switch (code) {
            case "E": return number(d.getFloat64(r, true));
            case "L": out.u8(1); return out.u8(d.getInt16(r, true) ? 1 : 0);
            case "M": return number(d.getInt16(r, true));
            case "N": return number(d.getInt32(r, true));
            case "C%": return text(out, r, wide(r));
            case "D%": return text(out, r + 2, d.getUint16(r, true));
            case "K%": {
                const rows = d.getInt32(r, true), columns = d.getInt32(r + 4, true);
                if (rows < 1 || columns < 1 || rows * columns > MAX_CELLS) throw new RangeError("an invalid or oversized array result");
                out.u8(5); out.u32(rows); out.u32(columns);
                for (let i = 0; i < rows * columns; ++i) number(d.getFloat64(r + 8 + 8 * i, true));
                return;
            }
            default: throw new TypeError("result type " + code + " is not supported in a page");
        }
    };
    // An entry can happen while the host answers another one's callback; each has its own fault.
    const guarded = call => {
        const outer = fault;
        fault = null;
        try {
            const value = call();
            if (fault) throw fault;
            return value;
        } finally {
            fault = outer;
        }
    };
    const call = (s, out) => {
        const procedure = s.name(), codes = [], blocks = [];
        for (let n = s.u32(); n > 0; --n) codes.push(s.name());
        try {
            guarded(() => {
                const args = codes.slice(1).map(code => argument(code, s, blocks));
                result(codes[0], enter(procedure, args), out);
            });
        } finally {
            release(blocks);
        }
    };
    const guest = {
        request(bytes) {
            const s = new In(bytes), out = new Out(), op = s.u8();
            if (op === 2) call(s, out);
            else {
                const name = s.name(), known = typeof wasm[name] === "function";
                if (op === 0 || !known) out.u8(known ? 1 : 0);
                else {
                    const value = guarded(() => enter(name, [])) | 0;
                    out.u8(1);
                    out.i32(value);
                }
            }
            return out.done();
        },
    };
    if (bytes.byteLength < 4 || new DataView(bytes.buffer, bytes.byteOffset, 4).getUint32(0, true) !== 0x6d736100) return startDotnet().then(() => guest);
    startModule();
    return guest;
}
