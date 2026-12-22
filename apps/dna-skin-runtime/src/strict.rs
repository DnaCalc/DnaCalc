//! JSON read with every size counted and every name used once, before any of it is given a meaning.

use std::fmt;

use serde::Serialize;
use serde::de::{DeserializeOwned, DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

use crate::blocks::Fault;

/// How large a document may be. The defaults hold a view with many pages and a full ribbon, and keep a
/// hostile one from costing more than reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub bytes: usize,
    pub depth: usize,
    /// Objects, arrays and plain values together.
    pub nodes: usize,
    /// Text values and member names together.
    pub strings: usize,
    pub string_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 1 << 20,
            depth: 64,
            nodes: 50_000,
            strings: 50_000,
            string_bytes: 32 << 10,
        }
    }
}

struct State {
    limits: Limits,
    nodes: usize,
    strings: usize,
    /// Where the reader stands. It is left as it was when an error stops the reading.
    path: String,
    depth: usize,
}

impl State {
    fn text<E: Error>(&mut self, text: &str) -> Result<(), E> {
        self.strings += 1;
        if self.strings > self.limits.strings {
            return Err(E::custom(format_args!("More than {} texts", self.limits.strings)));
        }
        if text.len() > self.limits.string_bytes {
            return Err(E::custom(format_args!("A text longer than {} bytes", self.limits.string_bytes)));
        }
        Ok(())
    }

    fn enter<E: Error>(&mut self) -> Result<(), E> {
        self.depth += 1;
        if self.depth > self.limits.depth {
            return Err(E::custom(format_args!("Nested deeper than {} levels", self.limits.depth)));
        }
        Ok(())
    }
}

/// The document, or the first problem with the path to it.
pub fn parse(source: &str, limits: Limits) -> Result<Value, Fault> {
    if source.len() > limits.bytes {
        return Err(Fault {
            path: "$".into(),
            reason: format!("The document is larger than {} bytes", limits.bytes),
        });
    }
    let mut state = State { limits, nodes: 0, strings: 0, path: String::new(), depth: 0 };
    let mut reader = serde_json::Deserializer::from_str(source);
    Node(&mut state)
        .deserialize(&mut reader)
        .and_then(|value| reader.end().map(|()| value))
        .map_err(|error| Fault {
            path: if state.path.is_empty() { "$".into() } else { state.path },
            reason: error.to_string(),
        })
}

/// Reads a document and gives every part of it a type. Sizes are bounded, no member is written twice, and no
/// member is there that nothing reads.
pub fn read<T: Serialize + DeserializeOwned>(source: &str) -> Result<T, Fault> {
    let value = parse(source, Limits::default())?;
    typed(&value)
}

/// Gives a value a type, as [`read`] does.
pub fn typed<T: Serialize + DeserializeOwned>(value: &Value) -> Result<T, Fault> {
    let document: T = serde_path_to_error::deserialize(value).map_err(|error| {
        let path = error.path().to_string();
        Fault { path: if path == "." { "$".into() } else { path }, reason: error.into_inner().to_string() }
    })?;
    let kept = serde_json::to_value(&document).expect("a document is plain data");
    match unread(value, &kept, "") {
        Some(path) => Err(Fault { path, reason: "Nothing reads this member".into() }),
        None => Ok(document),
    }
}

/// The first member of `written` that the typed document does not hold. An empty member that is left out when
/// the document is written again says nothing, and is no fault.
fn unread(written: &Value, kept: &Value, path: &str) -> Option<String> {
    match (written, kept) {
        (Value::Object(written), Value::Object(kept)) => written.iter().find_map(|(name, value)| {
            let at = member(path, name);
            match kept.get(name) {
                Some(kept) => unread(value, kept, &at),
                None => {
                    let empty = match value {
                        Value::Null | Value::Bool(false) => true,
                        Value::Array(list) => list.is_empty(),
                        Value::Object(members) => members.is_empty(),
                        _ => false,
                    };
                    (!empty).then_some(at)
                }
            }
        }),
        (Value::Array(written), Value::Array(kept)) => written
            .iter()
            .zip(kept)
            .enumerate()
            .find_map(|(index, (value, kept))| unread(value, kept, &format!("{path}[{index}]"))),
        _ => None,
    }
}

/// The path of a member of the object at `path`.
pub(crate) fn member(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}

struct Node<'a>(&'a mut State);

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, from: D) -> Result<Value, D::Error> {
        self.0.nodes += 1;
        if self.0.nodes > self.0.limits.nodes {
            return Err(D::Error::custom(format_args!("More than {} values", self.0.limits.nodes)));
        }
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = Value;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a JSON value")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Value, E> {
        Number::from_f64(value).map(Value::Number).ok_or_else(|| E::custom("A number out of range"))
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Value, E> {
        self.0.text(text)?;
        Ok(Value::String(text.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut from: A) -> Result<Value, A::Error> {
        let state = self.0;
        state.enter()?;
        let outside = state.path.len();
        let mut list = Vec::new();
        loop {
            state.path.push_str(&format!("[{}]", list.len()));
            let next = from.next_element_seed(Node(state))?;
            state.path.truncate(outside);
            match next {
                Some(value) => list.push(value),
                None => break,
            }
        }
        state.depth -= 1;
        Ok(Value::Array(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<Value, A::Error> {
        let state = self.0;
        state.enter()?;
        let outside = state.path.len();
        let mut members = Map::new();
        while let Some(name) = from.next_key::<String>()? {
            state.text(&name)?;
            state.path = member(&state.path, &name);
            if members.contains_key(&name) {
                return Err(A::Error::custom("This member is written twice"));
            }
            let value = from.next_value_seed(Node(state))?;
            state.path.truncate(outside);
            members.insert(name, value);
        }
        state.depth -= 1;
        Ok(Value::Object(members))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_dyh4q__a_document_is_read_within_its_limits_and_names_what_stopped_it() {
        let text = r#"{"a":[1,-2,2.5,null,true,"x\n"],"b":{"c":{}}}"#;
        assert_eq!(parse(text, Limits::default()).unwrap(), serde_json::from_str::<Value>(text).unwrap());
        let small = Limits { bytes: 60, depth: 4, nodes: 8, strings: 6, string_bytes: 10 };
        for (text, path, reason) in [
            (r#"{"a":{"b":[0,{"c":1,"c":2}]}}"#, "a.b[1].c", "This member is written twice"),
            (r#"{"a":[[[[]]]]}"#, "a[0][0][0]", "Nested deeper than 4 levels"),
            ("[1,2,3,4,5,6,7,8]", "[7]", "More than 8 values"),
            (r#"{"a":"1","b":"2","c":"3","d":"4"}"#, "$", "More than 6 texts"),
            (r#"{"a":["","longer than ten"]}"#, "a[1]", "A text longer than 10 bytes"),
            (r#"{"a":[1,}"#, "a[1]", "expected value"),
            ("{} {}", "$", "trailing characters"),
            (&format!("[{}]", " ".repeat(60)), "$", "The document is larger than 60 bytes"),
        ] {
            let fault = parse(text, small).unwrap_err();
            assert_eq!(fault.path, path, "{text}: {fault}");
            assert!(fault.reason.starts_with(reason), "{text}: {fault}");
        }
    }
}
