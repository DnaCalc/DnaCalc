// The host retains only the returned helpers. The add-in sees the Office association and error APIs.
pub(crate) const OFFICE_API: &str = r##"
(() => {
    const associations = new Map();
    const lookup = associations.get.bind(associations);
    const put = associations.set.bind(associations);
    const has = associations.has.bind(associations);
    const upper = Function.call.bind(String.prototype.toUpperCase);
    let sealed = false;
    const errors = new WeakMap();
    const errorCode = errors.get.bind(errors);
    const rememberError = errors.set.bind(errors);
    const ErrorCode = Object.freeze({
        divisionByZero: "#DIV/0!", invalidName: "#NAME?", invalidNumber: "#NUM!",
        invalidReference: "#REF!", invalidValue: "#VALUE!", notAvailable: "#N/A",
        nullReference: "#NULL!"
    });
    class FunctionError extends Error {
        constructor(code, message) {
            super(message);
            this.code = code;
            rememberError(this, code);
        }
    }
    globalThis.CustomFunctions = Object.freeze({
        Error: FunctionError, ErrorCode,
        associate(id, implementation) {
            if (sealed || typeof id !== "string" || typeof implementation !== "function")
                throw new TypeError("invalid custom function association");
            id = upper(id);
            if (has(id)) throw new TypeError("duplicate custom function association");
            put(id, implementation);
        }
    });
    const fromCharCode = String.fromCharCode;
    const charCodeAt = Function.call.bind(String.prototype.charCodeAt);
    const Units = Uint16Array;
    const define = Object.defineProperty;
    const isArray = Array.isArray;
    return {
        // Engines without a typed bridge (V8) build and read guest arrays through these.
        newArray: () => [],
        put: (array, index, value) => {
            define(array, index, { value, configurable: true, enumerable: true, writable: true });
        },
        length: array => array.length,
        at: (array, index) => array[index],
        isArray: value => isArray(value),
        lookup, has, errorCode, makeError: code => new FunctionError(code),
        seal: () => { sealed = true; },
        fromUnits(units) {
            let text = "";
            for (let i = 0; i < units.length; ++i) text += fromCharCode(units[i]);
            return text;
        },
        toUnits(text, max) {
            if (text.length > max) throw new RangeError("custom function text exceeds Excel's cell limit");
            const units = new Units(text.length);
            for (let i = 0; i < units.length; ++i) units[i] = charCodeAt(text, i);
            return units;
        }
    };
})()
"##;

