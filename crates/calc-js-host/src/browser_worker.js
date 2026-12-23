// The sub-Worker that runs one add-in for the engine-browser backend (dc-yx5hx): a script of Office.js
// custom functions, or a guest (`BrowserGuest`) whose script reads and answers requests that are bytes.
// A page serves this file as it is, with a content policy of its own (`BrowserWorker::serve_from`).
// The host blocks in Atomics.wait on the reply flag, so every reply goes through the shared
// buffer: flags[0] counts replies, flags[1] is the payload length, the payload starts at byte 16.
// Payload: kind u8 (0 value or ok, 1 execution error, 2 deferred promise, 3 registration error),
// then a value (kind 0 of a call) or text (u32 length, UTF-16 units). Values: 0 number f64,
// 1 boolean u8, 2 empty, 3 text, 4 error (u8 index; 7 is #CALC!), 5 matrix (u32 rows, u32 columns,
// then the cells). Arguments use the same values, with an error spelled as text.
// A guest's reply has raw bytes after its kind, and it can ask the host something first (kind 5, raw bytes).
// A call that names a request may give a Promise. Its result then goes by message, [request, the same bytes],
// since the host no longer waits. A streaming function sends such a message for each new value. A guest sends the result of a request it left open the same way.
// When a guest asks, the host answers in the same buffer: flags[2] counts its answers, flags[3] is the length after the kind
// at byte 16, which is 0 for an answer, 1 for another request to work on meanwhile, 2 for a failure's text.
(() => {
    "use strict";
    const listen = self.addEventListener.bind(self);
    const tell = self.postMessage.bind(self);
    const globalEval = eval;
    const A = Atomics;
    const makeUrl = URL.createObjectURL.bind(URL);
    const importModule = specifier => import(specifier);
    const Pending = Promise;
    const settledPromise = Promise.resolve();
    const isFinite_ = Number.isFinite;
    const stringOf = String;
    const whenSettled = Function.prototype.call.bind(Promise.prototype.then);
    const Requests = Map;
    const parse = JSON.parse.bind(JSON);
    let helpers;
    const CODES = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A"];
    const MAX_TEXT = 32767, MAX_ROWS = 1048576, MAX_COLUMNS = 16384;
    // The add-in gets no I/O: take the network and messaging surface off the global object.
    for (const name of ["fetch", "XMLHttpRequest", "WebSocket", "WebTransport", "EventSource",
        "importScripts", "postMessage", "indexedDB", "caches", "Worker", "SharedWorker",
        "BroadcastChannel", "MessageChannel", "close", "open", "navigator", "location"]) {
        for (let o = self; o; o = Object.getPrototypeOf(o)) {
            try { delete o[name]; } catch (_) { /* a non-configurable name stays */ }
        }
    }
    let flags, dv, shared, guest, out = 16, full = false;
    const need = n => {
        if (out + n > dv.byteLength) {
            full = true;
            throw new RangeError("result exceeds the browser bridge buffer");
        }
    };
    const u8 = v => { need(1); dv.setUint8(out++, v); };
    const u32 = v => { need(4); dv.setUint32(out, v, true); out += 4; };
    const f64 = v => { need(8); dv.setFloat64(out, v, true); out += 8; };
    const text = s => {
        s = stringOf(s);
        if (s.length > MAX_TEXT * 4) s = s.slice(0, 200);
        u32(s.length);
        need(s.length * 2);
        for (let i = 0; i < s.length; ++i) { dv.setUint16(out, s.charCodeAt(i), true); out += 2; }
    };
    const raw = bytes => { need(bytes.length); shared.set(bytes, out); out += bytes.length; };
    const describe = e => {
        try { return e && e.message !== undefined ? stringOf(e.message) : stringOf(e); } catch (_) { return "JavaScript threw"; }
    };
    const finish = (kind, fill) => {
        out = 16;
        try { u8(kind); if (fill) fill(); } catch (e) { out = 16; u8(1); text(describe(e)); }
        A.store(flags, 1, out - 16);
        A.add(flags, 0, 1);
        A.notify(flags, 0);
    };
    // A reply in bytes of its own: the host may be reading the shared buffer.
    const apart = (kind, fill) => {
        const held = [dv, shared, out];
        try {
            for (let size = 65536; ; size *= 16) {
                const last = size >= held[0].byteLength;
                const bytes = new ArrayBuffer(size);
                dv = new DataView(bytes); shared = new Uint8Array(bytes); out = 0; full = false;
                try { u8(kind); fill(); return shared.slice(0, out); } catch (e) {
                    if (full && !last) continue;
                    out = 0; u8(1); text(describe(e));
                    return shared.slice(0, out);
                }
            }
        } finally {
            [dv, shared, out] = held;
        }
    };
    const fail = (kind, e) => finish(kind, () => text(describe(e)));

    const writeScalar = v => {
        if (typeof v === "number") {
            if (isFinite_(v)) { u8(0); f64(v); } else { u8(4); u8(5); }
        } else if (typeof v === "boolean") { u8(1); u8(v ? 1 : 0); }
        else if (typeof v === "string") {
            if (v.length > MAX_TEXT) throw new RangeError("custom function text exceeds Excel's cell limit");
            u8(3); text(v);
        } else if (v === null || v === undefined) u8(2);
        else {
            const code = helpers.errorCode(v);
            const index = typeof code === "string" ? CODES.indexOf(code) : -1;
            if (index < 0) throw new TypeError("expected a scalar worksheet result");
            u8(4); u8(index);
        }
    };
    const writeOutput = (v, matrix) => {
        if (!(matrix && helpers.isArray(v))) return writeScalar(v);
        const rows = helpers.length(v);
        if (rows === 0) { u8(4); u8(7); return; }
        if (rows > MAX_ROWS) throw new RangeError("matrix exceeds Excel's row limit");
        let cols = 0;
        const lines = [];
        for (let i = 0; i < rows; ++i) {
            const row = helpers.at(v, i);
            if (!helpers.isArray(row)) throw new TypeError("matrix rows must be arrays");
            const width = helpers.length(row);
            if (i === 0) {
                cols = width;
                if (cols === 0 || cols > MAX_COLUMNS) throw new RangeError("invalid matrix width");
            }
            if (cols !== width) throw new RangeError("matrix rows differ in length");
            lines.push(row);
        }
        u8(5); u32(rows); u32(cols);
        for (const row of lines) for (let j = 0; j < cols; ++j) writeScalar(helpers.at(row, j));
    };

    const readValue = (view, cursor, scalarOnly) => {
        const tag = view.getUint8(cursor.p++);
        switch (tag) {
            case 0: { const n = view.getFloat64(cursor.p, true); cursor.p += 8; return n; }
            case 1: return view.getUint8(cursor.p++) !== 0;
            case 2: return null;
            case 3: return readText(view, cursor);
            case 4: return helpers.makeError(readText(view, cursor));
            case 5: {
                if (scalarOnly) throw new TypeError("expected a scalar worksheet value");
                const rows = view.getUint32(cursor.p, true), cols = view.getUint32(cursor.p + 4, true);
                cursor.p += 8;
                const outer = helpers.newArray();
                for (let i = 0; i < rows; ++i) {
                    const inner = helpers.newArray();
                    for (let j = 0; j < cols; ++j) helpers.put(inner, j, readValue(view, cursor, true));
                    helpers.put(outer, i, inner);
                }
                return outer;
            }
            default: throw new TypeError("unknown wire value");
        }
    };
    const readText = (view, cursor) => {
        const n = view.getUint32(cursor.p, true);
        cursor.p += 4;
        const units = new Uint16Array(n);
        for (let i = 0; i < n; ++i) { units[i] = view.getUint16(cursor.p, true); cursor.p += 2; }
        return helpers.fromUnits(units);
    };
    const readArguments = bytes => {
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        const cursor = { p: 0 };
        const count = view.getUint32(cursor.p, true);
        cursor.p += 4;
        const args = [];
        for (let i = 0; i < count; ++i) {
            const kind = view.getUint8(cursor.p++);
            if (kind === 0) args.push(readValue(view, cursor, false));
            else {
                const n = view.getUint32(cursor.p, true);
                cursor.p += 4;
                const packed = helpers.newArray();
                for (let j = 0; j < n; ++j) helpers.put(packed, j, readValue(view, cursor, false));
                args.push(packed);
            }
        }
        return args;
    };

    // The calls whose Promise the host waits for, with the invocation object each function was given.
    const waiting = new Requests();
    const settle = (request, kind, fill) => {
        if (waiting.delete(request)) tell([request, apart(kind, fill)]);
    };
    const cancel = request => {
        const info = waiting.get(request);
        waiting.delete(request);
        if (info && typeof info.onCanceled === "function") info.onCanceled();
    };
    const errorIndex = e => {
        const code = helpers.errorCode(e);
        return typeof code === "string" ? CODES.indexOf(code) : -1;
    };

    // Let the function send values from now on. Those of one turn of its code go as one message, the last.
    const stream = (m, info) => {
        let latest;
        const send = () => {
            const bytes = latest;
            latest = undefined;
            if (waiting.get(m.request) === info) tell([m.request, bytes]);
        };
        const push = (kind, fill) => {
            if (waiting.get(m.request) !== info) return;
            if (!latest) whenSettled(settledPromise, send);
            latest = apart(kind, fill);
        };
        waiting.set(m.request, info);
        info.setResult = value => push(0, () => writeOutput(value, m.matrix));
        return push;
    };

    const invoke = m => {
        const implementation = helpers.lookup(m.id);
        if (!implementation) return fail(1, "function is not associated");
        let value;
        const info = Object.create(null);
        const push = m.stream && m.request !== undefined ? stream(m, info) : undefined;
        try {
            const args = readArguments(m.args);
            const given = parse(m.invocation);
            for (const key of Object.keys(given)) info[key] = given[key];
            info.isInValuePreview = false;
            args.push(info);
            value = implementation(...args);
        } catch (e) {
            const index = errorIndex(e);
            const [kind, fill] = index >= 0 ? [0, () => { u8(4); u8(index); }] : [1, () => text(describe(e))];
            if (!push) return finish(kind, fill);
            push(kind, fill);
        }
        if (push) return finish(2);
        if (value instanceof Pending) {
            if (m.request !== undefined) {
                waiting.set(m.request, info);
                whenSettled(value, v => settle(m.request, 0, () => writeOutput(v, m.matrix)), e => {
                    const index = errorIndex(e);
                    if (index >= 0) settle(m.request, 0, () => { u8(4); u8(index); });
                    else settle(m.request, 1, () => text(describe(e)));
                });
            }
            return finish(2);
        }
        finish(0, () => writeOutput(value, m.matrix));
    };

    // Block until the host has answered. Its reading of the workbook happens while this Worker waits.
    const ask = bytes => {
        if (bytes.length + 1 > dv.byteLength - 16) throw new RangeError("the request exceeds the browser bridge buffer");
        let seen = A.load(flags, 2);
        finish(5, () => raw(bytes));
        for (;;) {
            while (A.load(flags, 2) === seen) A.wait(flags, 2, seen);
            seen = A.load(flags, 2);
            const kind = shared[16], answer = shared.slice(17, 17 + A.load(flags, 3));
            if (kind === 0) return answer;
            if (kind === 2) throw new Error(new TextDecoder().decode(answer));
            // What this request asks for itself is answered in the same buffer, and is not the answer to wait for.
            serve(answer, () => { seen = A.load(flags, 2); });
        }
    };
    const serve = (bytes, replying) => {
        let reply, fault;
        try { reply = guest.request(bytes); } catch (e) { fault = [e]; }
        replying?.();
        if (fault) return fail(1, fault[0]);
        finish(0, () => raw(reply));
    };

    listen("message", event => {
        const m = event.data;
        try {
            switch (m.op) {
                case "init":
                    helpers = globalEval(m.api);
                    flags = new Int32Array(m.sab);
                    dv = new DataView(m.sab);
                    shared = new Uint8Array(m.sab);
                    finish(0);
                    tell(1);
                    return;
                case "load":
                    if (m.module) {
                        const url = makeUrl(new Blob([m.source], { type: "text/javascript" }));
                        importModule(url).then(() => { helpers.seal(); finish(0); }, e => fail(3, e));
                        return;
                    }
                    globalEval(m.source);
                    helpers.seal();
                    return finish(0);
                case "has":
                    for (const id of m.ids) {
                        if (!helpers.has(id)) return fail(3, id + " has no CustomFunctions.associate entry");
                    }
                    return finish(0);
                case "call":
                    return invoke(m);
                case "cancel":
                    try { cancel(m.request); } catch (_) { /* the add-in's own fault, with nobody to tell */ }
                    return;
                case "guest": {
                    const made = globalEval(m.source)(m.bytes, ask, (request, bytes) => tell([request, apart(0, () => raw(bytes))]));
                    if (made instanceof Pending) {
                        made.then(value => { guest = value; finish(0); }, e => fail(3, e));
                        return;
                    }
                    guest = made;
                    return finish(0);
                }
                case "request":
                    return serve(m.bytes);
            }
        } catch (e) {
            fail(m.op === "call" ? 1 : 3, e);
        }
    });
})();
