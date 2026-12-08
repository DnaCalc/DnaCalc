//! `dnacalc-witness-set/2` (bead dc-yd5jd; design `docs/design/function-test-portfolio.md`
//! section 8; specification `docs/reference/function-test-kit.md` section 8): one JSON object per
//! line, the header first, every value in the typed form of `typed.rs` (`{"missing": true}` for an
//! omitted argument), no engine output.
//!
//! [`WitnessSet::decode`] reads both versions into the same rows, so the judge, `pin` and `read`
//! keep one route. A row holds its arguments as version 1's tokens wherever such a token decodes
//! back to the same value, and as the typed form otherwise (text that reads as `0x` and 16 hex
//! digits, text with a lone surrogate, an omitted argument); its result likewise, in the result
//! encoding or as the typed form's JSON text. [`decode_argument`] and [`decode_result`] read both,
//! so no value is rewritten on the way.
//!
//! A row's `id` is the first 16 hex digits of the SHA-256 of the RFC 8785 canonical JSON of
//! `{"function", "args", "forms", "context"}`: the set's function, the typed arguments, one form
//! per argument (all `cell` when the row gives none) and the reading's invocation object. The
//! decoder recomputes every id and refuses a file where one differs.

use crate::portfolio::{Form, typed_value};
use crate::typed::compare;
use crate::value::{CalcValue, CoreValue};
use crate::witness::{
    ReadingSource, WitnessInvocation, WitnessRow, WitnessSet, decode_argument, decode_formed_argument, decode_result,
    encode_result,
};
use serde_json::{Map, Value, json};

/// The format string of a version 2 witness set.
pub const WITNESS_SET_FORMAT_2: &str = "dnacalc-witness-set/2";

/// The reasons a row may give in `why`; a reason ending in `:` takes a name after it.
pub const WHY: [&str; 11] = [
    "pair",
    "cell",
    "edge:",
    "random",
    "regression",
    "representative",
    "conflict",
    "class-sensitive",
    "lesson:",
    "note:",
    "usage",
];

/// The header fields, in the order the encoder writes them; any other field follows, sorted.
const HEADER_ORDER: [&str; 9] = [
    "format",
    "profile",
    "function",
    "aliases",
    "readings",
    "classifier",
    "axes",
    "selection",
    "coverage",
];

const READING_FIELDS: [&str; 9] = [
    "id",
    "excel_build",
    "os",
    "bitness",
    "cpu",
    "capture_date",
    "excel_key",
    "invocation",
    "provenance",
];

const ROW_FIELDS: [&str; 8] = [
    "id",
    "args",
    "forms",
    "expected",
    "reading",
    "other",
    "why",
    "provenance",
];

/// What a version 2 row carries beyond the fields both versions share.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowV2 {
    /// One per argument; `None` means every argument stood in a cell.
    pub forms: Option<Vec<Form>>,
    /// Further readings of the same invocation: (reading id, Excel's result in the row encoding).
    pub other: Vec<(String, String)>,
    pub why: Vec<String>,
    /// DnaCalc's bookkeeping (`bead`, `commit`, `locator`), which another implementation may ignore.
    pub provenance: Option<Map<String, Value>>,
}

/// The typed form of a value (`{"missing": true}` for an omitted argument).
pub fn typed_json(value: &CalcValue) -> Result<Value, String> {
    if value.is_missing() {
        return Ok(json!({"missing": true}));
    }
    if !crate::typed::representable(value) {
        return Err(format!("{value:?} has no typed form"));
    }
    serde_json::from_str(&crate::typed::value_out(value).compact()).map_err(|e| e.to_string())
}

fn same(a: &CalcValue, b: &CalcValue) -> bool {
    compare(a, b).is_none() && a.is_missing() == b.is_missing()
}

fn v1_scalar(value: &CalcValue) -> Option<Value> {
    Some(match value.core() {
        CoreValue::Number(n) => json!(format!("0x{:016x}", n.to_bits())),
        CoreValue::Logical(b) => json!(b),
        CoreValue::Empty => Value::Null,
        CoreValue::Error(code) => json!({"error": format!("{code:?}")}),
        CoreValue::Text(text) => json!(String::from_utf16(text.utf16_code_units()).ok()?),
        _ => return None,
    })
}

/// An argument as a row holds it: version 1's token when that token decodes back to the same
/// value, the typed form otherwise.
pub fn argument_token(value: &CalcValue) -> Result<Value, String> {
    let v1 = match value.as_array() {
        Some(array) => (0..array.shape().rows)
            .map(|r| {
                (0..array.shape().cols)
                    .map(|c| array.get(r, c).and_then(v1_scalar))
                    .collect::<Option<Vec<Value>>>()
                    .map(Value::Array)
            })
            .collect::<Option<Vec<Value>>>()
            .map(Value::Array),
        None => v1_scalar(value),
    };
    match v1 {
        Some(token) if decode_argument(&token, "token").is_ok_and(|back| same(&back, value)) => {
            Ok(token)
        }
        _ => typed_json(value),
    }
}

/// A result as a row holds it: the result encoding when it decodes back to the same value, the
/// typed form's JSON text otherwise.
pub fn result_token(value: &CalcValue) -> Result<String, String> {
    match encode_result(value) {
        Some(text) if decode_result(&text).is_ok_and(|back| same(&back, value)) => Ok(text),
        _ => typed_json(value).map(|v| v.to_string()),
    }
}

/// RFC 8785 canonical JSON of a value made of objects, arrays, strings, booleans, null and
/// integers (the only numbers a witness set holds).
pub fn canonical_json(value: &Value) -> Result<String, String> {
    let mut out = String::new();
    canonical_into(value, &mut out)?;
    Ok(out)
}

fn canonical_into(value: &Value, out: &mut String) -> Result<(), String> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match (n.as_u64(), n.as_i64()) {
            (Some(u), _) if u < 1 << 53 => out.push_str(&u.to_string()),
            (_, Some(i)) if i > -(1 << 53) => out.push_str(&i.to_string()),
            _ => return Err(format!("{n} is not an integer of at most 53 bits")),
        },
        Value::String(text) => {
            out.push('"');
            for c in text.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\u{8}' => out.push_str("\\b"),
                    '\t' => out.push_str("\\t"),
                    '\n' => out.push_str("\\n"),
                    '\u{c}' => out.push_str("\\f"),
                    '\r' => out.push_str("\\r"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_into(item, out)?;
            }
            out.push(']');
        }
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_into(&Value::String(key.clone()), out)?;
                out.push(':');
                canonical_into(&fields[key], out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// The invocation context a row id covers: the reading's invocation without its capture date
/// (which version 2 records on the reading).
pub fn context_json(invocation: Option<&WitnessInvocation>) -> Value {
    let mut context = invocation.map_or_else(WitnessInvocation::default, Clone::clone);
    context.capture_date = None;
    context.to_json()
}

/// A row's id: the first 16 hex digits of the SHA-256 of the canonical
/// `{"function", "args", "forms", "context"}`.
pub fn row_id(
    function: &str,
    args: &[Value],
    forms: Option<&[Form]>,
    context: &Value,
) -> Result<String, String> {
    let forms: Vec<&str> = match forms {
        Some(forms) => forms.iter().map(|f| form_name(*f)).collect(),
        None => vec!["cell"; args.len()],
    };
    let doc = json!({"function": function, "args": args, "forms": forms, "context": context});
    Ok(crate::sha256_hex(canonical_json(&doc)?.as_bytes())[..16].to_owned())
}

fn form_name(form: Form) -> &'static str {
    match form {
        Form::Cell => "cell",
        Form::Literal => "literal",
    }
}

fn form_of(node: &Value, path: &str) -> Result<Form, String> {
    match node.as_str() {
        Some("cell") => Ok(Form::Cell),
        Some("literal") => Ok(Form::Literal),
        _ => Err(format!("{path}: a form is \"cell\" or \"literal\"")),
    }
}

fn known_fields(node: &Map<String, Value>, known: &[&str], path: &str) -> Result<(), String> {
    match node.keys().find(|k| !known.contains(&k.as_str())) {
        Some(key) => Err(format!("{path}.{key}: unknown field")),
        None => Ok(()),
    }
}

fn opt_text(node: &Map<String, Value>, name: &str, path: &str) -> Result<Option<String>, String> {
    match node.get(name) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("{path}.{name}: a string is required")),
    }
}

fn opt_object<'a>(
    node: &'a Map<String, Value>,
    name: &str,
    path: &str,
) -> Result<Option<&'a Map<String, Value>>, String> {
    match node.get(name) {
        None => Ok(None),
        Some(Value::Object(fields)) => Ok(Some(fields)),
        Some(_) => Err(format!("{path}.{name}: an object is required")),
    }
}

fn reading(node: &Value, path: &str) -> Result<ReadingSource, String> {
    let node = node
        .as_object()
        .ok_or_else(|| format!("{path}: an object is required"))?;
    known_fields(node, &READING_FIELDS, path)?;
    let id = opt_text(node, "id", path)?.ok_or_else(|| format!("{path}.id: required"))?;
    let cpu = opt_object(node, "cpu", path)?;
    if let Some(cpu) = cpu {
        known_fields(
            cpu,
            &["vendor", "family", "model", "brand"],
            &format!("{path}.cpu"),
        )?;
    }
    let mut invocation = match node.get("invocation") {
        None => WitnessInvocation::default(),
        Some(inv) => {
            if inv.get("capture_date").is_some() {
                return Err(format!(
                    "{path}.invocation.capture_date: version 2 records it on the reading"
                ));
            }
            if inv
                .as_object()
                .is_some_and(|f| f.values().any(Value::is_null))
            {
                return Err(format!(
                    "{path}.invocation: absent facts are absent, never null"
                ));
            }
            WitnessInvocation::decode(inv, &format!("{path}.invocation"))?
        }
    };
    invocation.capture_date = opt_text(node, "capture_date", path)?;
    for name in ["excel_key"] {
        opt_text(node, name, path)?;
    }
    let provenance = opt_object(node, "provenance", path)?;
    Ok(ReadingSource {
        source: provenance
            .and_then(|p| p.get("locator"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        excel_build: opt_text(node, "excel_build", path)?,
        platform: opt_text(node, "os", path)?,
        bitness: opt_text(node, "bitness", path)?,
        cpu: match cpu {
            Some(cpu) => opt_text(cpu, "brand", &format!("{path}.cpu"))?,
            None => None,
        },
        invocation: (!invocation.is_empty()).then_some(invocation),
        id,
    })
}

/// A reading as version 2 writes it, from what a version 1 reading recorded: the platform as
/// `os`, the CPU as its brand string, the capture date on the reading, the source as the
/// provenance's locator.
pub fn reading_object(source: &ReadingSource) -> Map<String, Value> {
    let mut node = Map::new();
    node.insert("id".into(), json!(source.id));
    for (key, value) in [
        ("excel_build", &source.excel_build),
        ("os", &source.platform),
        ("bitness", &source.bitness),
    ] {
        if let Some(value) = value {
            node.insert(key.into(), json!(value));
        }
    }
    if let Some(brand) = &source.cpu {
        node.insert("cpu".into(), json!({"brand": brand}));
    }
    if let Some(date) = source
        .invocation
        .as_ref()
        .and_then(|i| i.capture_date.as_ref())
    {
        node.insert("capture_date".into(), json!(date));
    }
    let context = context_json(source.invocation.as_ref());
    if context.as_object().is_some_and(|c| !c.is_empty()) {
        node.insert("invocation".into(), context);
    }
    if !source.source.is_empty() {
        node.insert("provenance".into(), json!({"locator": source.source}));
    }
    node
}

fn header_line(header: &Map<String, Value>) -> String {
    let mut keys: Vec<&String> = header.keys().collect();
    keys.sort_by_key(|k| {
        (
            HEADER_ORDER
                .iter()
                .position(|o| o == k)
                .unwrap_or(HEADER_ORDER.len()),
            (*k).clone(),
        )
    });
    let fields: Vec<String> = keys
        .into_iter()
        .map(|k| format!("{}:{}", json!(k), header[k]))
        .collect();
    format!("{{{}}}", fields.join(","))
}

fn context_of<'a>(set: &'a WitnessSet, reading: &str) -> Option<&'a WitnessInvocation> {
    set.readings
        .iter()
        .find(|r| r.id == reading)
        .and_then(|r| r.invocation.as_ref())
}

impl WitnessSet {
    /// The typed arguments of a row and its id under this set's function and readings. The forms
    /// are the argument tokens' (`decode_formed_argument`); a row's `forms`, when given, agree.
    pub fn typed_row(&self, row: &WitnessRow) -> Result<(Vec<Value>, String), String> {
        if row.result_index.is_some() {
            return Err(format!(
                "{}: version 2 holds whole results, not result_index",
                row.id
            ));
        }
        let args = row
            .args
            .iter()
            .enumerate()
            .map(|(i, token)| {
                typed_json(&decode_formed_argument(token, &format!("{}.args[{i}]", row.id))?.0)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let forms = crate::witness::token_forms(&row.args, &row.id)?;
        if let Some(given) = row.v2.as_ref().and_then(|v| v.forms.as_deref())
            && forms.as_deref().map_or_else(
                || given.iter().any(|f| *f != Form::Cell),
                |forms| forms != given,
            )
        {
            return Err(format!("{}: its forms are not its argument tokens'", row.id));
        }
        let id = row_id(
            &self.function,
            &args,
            forms.as_deref(),
            &context_json(context_of(self, &row.reading)),
        )?;
        Ok((args, id))
    }

    /// The set as a `dnacalc-witness-set/2` file. Each row's `id` must be the id its content gives
    /// ([`WitnessSet::typed_row`]); readings decoded from a version 2 file are written as they were.
    pub fn encode_v2(&self) -> Result<String, String> {
        let mut header = self.header.clone().unwrap_or_default();
        header.insert("format".into(), json!(WITNESS_SET_FORMAT_2));
        header.insert("function".into(), json!(self.function));
        let written: Vec<Value> = header
            .get("readings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let readings: Vec<Value> = self
            .readings
            .iter()
            .map(|r| {
                written
                    .iter()
                    .find(|w| w.get("id").and_then(Value::as_str) == Some(r.id.as_str()))
                    .cloned()
                    .unwrap_or_else(|| Value::Object(reading_object(r)))
            })
            .collect();
        header.insert("readings".into(), Value::Array(readings));
        let mut out = header_line(&header);
        out.push('\n');
        for row in &self.witnesses {
            let (args, id) = self.typed_row(row)?;
            if row.id != id {
                return Err(format!("row {}: its content gives the id {id}", row.id));
            }
            let mut fields = vec![
                format!("\"id\":{}", json!(id)),
                format!("\"args\":{}", Value::Array(args)),
            ];
            let v2 = row.v2.clone().unwrap_or_default();
            if let Some(forms) = crate::witness::token_forms(&row.args, &id)? {
                let names: Vec<&str> = forms.iter().map(|f| form_name(*f)).collect();
                fields.push(format!("\"forms\":{}", json!(names)));
            }
            let expected = |text: &str| -> Result<Value, String> {
                typed_json(&decode_result(text).map_err(|e| format!("row {id}: {e}"))?)
            };
            fields.push(format!("\"expected\":{}", expected(&row.expected)?));
            fields.push(format!("\"reading\":{}", json!(row.reading)));
            if !v2.other.is_empty() {
                let other = v2
                    .other
                    .iter()
                    .map(|(reading, result)| {
                        Ok(format!(
                            "{{\"reading\":{},\"expected\":{}}}",
                            json!(reading),
                            expected(result)?
                        ))
                    })
                    .collect::<Result<Vec<String>, String>>()?;
                fields.push(format!("\"other\":[{}]", other.join(",")));
            }
            if v2.why.is_empty() {
                return Err(format!("row {id}: a row gives at least one reason"));
            }
            fields.push(format!("\"why\":{}", json!(v2.why)));
            if let Some(provenance) = &v2.provenance {
                fields.push(format!(
                    "\"provenance\":{}",
                    Value::Object(provenance.clone())
                ));
            }
            out.push_str(&format!("{{{}}}\n", fields.join(",")));
        }
        Ok(out)
    }
}

fn check_why(why: &[Value], path: &str) -> Result<Vec<String>, String> {
    if why.is_empty() {
        return Err(format!("{path}: a row gives at least one reason"));
    }
    why.iter()
        .map(|reason| {
            let text = reason
                .as_str()
                .ok_or_else(|| format!("{path}: a reason is a string"))?;
            let known = WHY.iter().any(|w| match w.strip_suffix(':') {
                Some(prefix) => text
                    .strip_prefix(prefix)
                    .and_then(|rest| rest.strip_prefix(':'))
                    .is_some_and(|name| !name.is_empty()),
                None => text == *w,
            });
            known
                .then(|| text.to_owned())
                .ok_or_else(|| format!("{path}: {text:?} is not a reason of the closed list"))
        })
        .collect()
}

/// Reads a version 2 file whose first line is its header.
pub(crate) fn decode(text: &str) -> Result<WitnessSet, String> {
    let mut lines = text.split('\n').enumerate();
    let (_, first) = lines.next().unwrap_or_default();
    let header: Value =
        serde_json::from_str(first).map_err(|e| format!("witness set line 1: {e}"))?;
    let Value::Object(mut header) = header else {
        return Err("witness set line 1: the header is an object".into());
    };
    if header.get("format").and_then(Value::as_str) != Some(WITNESS_SET_FORMAT_2) {
        return Err(format!("witness set: format is not {WITNESS_SET_FORMAT_2}"));
    }
    let function =
        opt_text(&header, "function", "header")?.ok_or("header.function: a string is required")?;
    if let Some(aliases) = header.get("aliases")
        && !aliases
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
    {
        return Err("header.aliases: a list of names is required".into());
    }
    let readings = header
        .get("readings")
        .and_then(Value::as_array)
        .ok_or("header.readings: a list is required")?
        .iter()
        .enumerate()
        .map(|(i, r)| reading(r, &format!("readings[{i}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let selection = header
        .get("selection")
        .map(|s| s.as_str().map_or_else(|| s.to_string(), str::to_owned))
        .unwrap_or_default();
    header.remove("format");
    header.remove("function");
    let mut set = WitnessSet {
        function,
        selection,
        readings,
        witnesses: Vec::new(),
        header: Some(header),
    };
    let mut lines = lines.peekable();
    while let Some((n, line)) = lines.next() {
        if line.is_empty() && lines.peek().is_none() {
            break;
        }
        let path = format!("line {}", n + 1);
        let node: Value = serde_json::from_str(line).map_err(|e| format!("{path}: {e}"))?;
        let node = node
            .as_object()
            .ok_or_else(|| format!("{path}: a row is an object"))?;
        known_fields(node, &ROW_FIELDS, &path)?;
        let id = opt_text(node, "id", &path)?.ok_or_else(|| format!("{path}.id: required"))?;
        let reading_id =
            opt_text(node, "reading", &path)?.ok_or_else(|| format!("{path}.reading: required"))?;
        let listed = |r: &str| set.readings.iter().any(|s| s.id == r);
        if !listed(&reading_id) {
            return Err(format!("{path}: reading {reading_id} is not listed"));
        }
        let typed = node
            .get("args")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{path}.args: a list is required"))?;
        let forms = match node.get("forms") {
            None => None,
            Some(Value::Array(forms)) if forms.len() == typed.len() => Some(
                forms
                    .iter()
                    .map(|f| form_of(f, &format!("{path}.forms")))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Some(_) => return Err(format!("{path}.forms: one form per argument")),
        };
        // Each argument as a token that carries its form (`{"literal"}`, `{"range"}`).
        let args = typed
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let form = forms.as_ref().map_or(Form::Cell, |f| f[i]);
                typed_value(a)
                    .and_then(|v| crate::witness::formed_token(&v, form))
                    .map_err(|e| format!("{path}.args[{i}]: {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let result = |node: Option<&Value>, at: &str| -> Result<String, String> {
            let node = node.ok_or_else(|| format!("{at}: required"))?;
            let value = typed_value(node).map_err(|e| format!("{at}: {e}"))?;
            if value.is_missing() {
                return Err(format!("{at}: a result is never missing"));
            }
            result_token(&value)
        };
        let expected = result(node.get("expected"), &format!("{path}.expected"))?;
        let mut other = Vec::new();
        for (i, o) in node
            .get("other")
            .map(|o| {
                o.as_array()
                    .ok_or(format!("{path}.other: a list is required"))
            })
            .transpose()?
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{path}.other[{i}]");
            let o = o
                .as_object()
                .ok_or_else(|| format!("{at}: an object is required"))?;
            known_fields(o, &["reading", "expected"], &at)?;
            let r =
                opt_text(o, "reading", &at)?.ok_or_else(|| format!("{at}.reading: required"))?;
            if !listed(&r) {
                return Err(format!("{at}: reading {r} is not listed"));
            }
            other.push((r, result(o.get("expected"), &format!("{at}.expected"))?));
        }
        let why = check_why(
            node.get("why")
                .and_then(Value::as_array)
                .ok_or_else(|| format!("{path}.why: a list is required"))?,
            &format!("{path}.why"),
        )?;
        let row = WitnessRow {
            id,
            args,
            result_index: None,
            expected,
            reading: reading_id,
            calc_func: None,
            v2: Some(RowV2 {
                forms,
                other,
                why,
                provenance: opt_object(node, "provenance", &path)?.cloned(),
            }),
        };
        let (_, recomputed) = set.typed_row(&row)?;
        if recomputed != row.id {
            return Err(format!(
                "{path}: id {} differs from {recomputed}, the id its content gives",
                row.id
            ));
        }
        set.witnesses.push(row);
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ExcelText, WorksheetErrorCode};

    fn text_units(units: &[u16]) -> CalcValue {
        CalcValue::text(ExcelText::from_utf16_code_units(units.to_vec()))
    }

    fn sample() -> WitnessSet {
        let reading = ReadingSource {
            id: "r1".into(),
            source: "OxFunc-Evidence cache/oracle/build-20131/BINOM.DIST.jsonl".into(),
            excel_build: Some("20131".into()),
            platform: Some("Windows".into()),
            bitness: None,
            cpu: Some("AMD Ryzen 7 4800H with Radeon Graphics".into()),
            invocation: Some(WitnessInvocation {
                input_transport: Some("cell_value2_bulk".into()),
                capture_date: Some("2026-11-06".into()),
                ..Default::default()
            }),
        };
        let mut set = WitnessSet {
            function: "LEN".into(),
            selection: String::new(),
            readings: vec![reading],
            witnesses: Vec::new(),
            header: None,
        };
        let one = CalcValue::number(1.0);
        let rows: [(Vec<CalcValue>, CalcValue); 4] = [
            // Text that version 1 would read as the number 1.
            (
                vec![CalcValue::text(ExcelText::from_interop_assignment(
                    "0x3ff0000000000000",
                ))],
                CalcValue::number(18.0),
            ),
            // A lone surrogate, CR and LF.
            (
                vec![text_units(&[0xd800, 0x0d, 0x0a])],
                CalcValue::number(3.0),
            ),
            (
                vec![one.clone(), CalcValue::missing()],
                CalcValue::number(1.0),
            ),
            (
                vec![CalcValue::error(WorksheetErrorCode::GettingData)],
                text_units(&[0xdc00]),
            ),
        ];
        for (args, expected) in rows {
            let mut row = WitnessRow {
                id: String::new(),
                args: args.iter().map(|a| argument_token(a).unwrap()).collect(),
                result_index: None,
                expected: result_token(&expected).unwrap(),
                reading: "r1".into(),
                calc_func: None,
                v2: Some(RowV2 {
                    why: vec!["pair".into(), "edge:k=n".into()],
                    ..Default::default()
                }),
            };
            row.id = set.typed_row(&row).unwrap().1;
            set.witnesses.push(row);
        }
        set
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn values_version_1_cannot_hold_survive_a_round_trip() {
        let set = sample();
        // The rows hold version 1 tokens where those read back exactly, the typed form otherwise.
        let units: String = "0x3ff0000000000000"
            .encode_utf16()
            .map(|u| format!("{u:04x}"))
            .collect();
        assert_eq!(set.witnesses[0].args[0], json!({ "text": units }));
        assert_eq!(
            set.witnesses[2].args,
            vec![json!("0x3ff0000000000000"), json!({"missing": true})]
        );
        assert_eq!(set.witnesses[3].args, vec![json!({"error": "GettingData"})]);
        assert_eq!(set.witnesses[3].expected, r#"{"text":"dc00"}"#);
        let text = set.encode_v2().unwrap();
        let back = WitnessSet::decode(text.as_bytes()).unwrap();
        assert_eq!(back.witnesses.len(), 4);
        for (a, b) in set.witnesses.iter().zip(&back.witnesses) {
            assert_eq!((&a.id, &a.args, &a.expected), (&b.id, &b.args, &b.expected));
            for (x, y) in a.args.iter().zip(&b.args) {
                let (x, y) = (
                    decode_argument(x, "a").unwrap(),
                    decode_argument(y, "b").unwrap(),
                );
                assert!(same(&x, &y));
            }
        }
        assert_eq!(
            decode_argument(&back.witnesses[1].args[0], "a")
                .unwrap()
                .as_text()
                .unwrap()
                .utf16_code_units(),
            &[0xd800, 0x0d, 0x0a]
        );
        // The capture date is the reading's; the context the ids cover leaves it out.
        let reading = &back.readings[0];
        assert_eq!(
            reading.invocation.as_ref().unwrap().capture_date.as_deref(),
            Some("2026-11-06")
        );
        let header: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(header["readings"][0]["capture_date"], "2026-11-06");
        assert_eq!(header["readings"][0]["os"], "Windows");
        assert_eq!(
            header["readings"][0]["cpu"]["brand"],
            "AMD Ryzen 7 4800H with Radeon Graphics"
        );
        assert!(
            header["readings"][0]["invocation"]
                .get("capture_date")
                .is_none()
        );
        // Writing the decoded set again gives the same bytes.
        assert_eq!(back.encode_v2().unwrap(), text);
        assert!(text.lines().nth(1).unwrap().starts_with(r#"{"id":""#));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_decoder_refuses_a_wrong_id_an_unlisted_reading_and_an_unknown_reason() {
        let text = sample().encode_v2().unwrap();
        let id = sample().witnesses[0].id.clone();
        let wrong = text.replacen(&id, "0000000000000000", 1);
        assert!(
            WitnessSet::decode(wrong.as_bytes())
                .unwrap_err()
                .contains("differs from")
        );
        let unlisted = text.replacen("\"reading\":\"r1\"", "\"reading\":\"r9\"", 1);
        assert!(
            WitnessSet::decode(unlisted.as_bytes())
                .unwrap_err()
                .contains("not listed")
        );
        let reason = text.replacen("\"edge:k=n\"", "\"edge:\"", 1);
        assert!(
            WitnessSet::decode(reason.as_bytes())
                .unwrap_err()
                .contains("closed list")
        );
        let engine = text.replacen("\"why\":", "\"calc_func\":\"0x0\",\"why\":", 1);
        assert!(
            WitnessSet::decode(engine.as_bytes())
                .unwrap_err()
                .contains("unknown field")
        );
        // A row that does not compute its id is not written.
        let mut set = sample();
        set.witnesses[0].id = "oc17535".into();
        assert!(set.encode_v2().is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ids_are_the_hash_of_the_canonical_identity() {
        assert_eq!(
            canonical_json(&json!({"b": [1, true, null], "a": "\u{1}\"\n é"})).unwrap(),
            "{\"a\":\"\\u0001\\\"\\n é\",\"b\":[1,true,null]}"
        );
        assert!(canonical_json(&json!(0.5)).is_err());
        // The design's example row (section 8), with no recorded invocation.
        let args = [
            json!({"number": "3ff0000000000000"}),
            json!({"number": "4028000000000000"}),
            json!({"number": "3fd33333333337e5"}),
            json!({"number": "0000000000000000"}),
        ];
        let id = row_id("BINOM.DIST", &args, None, &json!({})).unwrap();
        let doc = r#"{"args":[{"number":"3ff0000000000000"},{"number":"4028000000000000"},{"number":"3fd33333333337e5"},{"number":"0000000000000000"}],"context":{},"forms":["cell","cell","cell","cell"],"function":"BINOM.DIST"}"#;
        assert_eq!(id, crate::sha256_hex(doc.as_bytes())[..16]);
        let literal = row_id("BINOM.DIST", &args, Some(&[Form::Literal; 4]), &json!({})).unwrap();
        assert_ne!(id, literal);
    }
}
