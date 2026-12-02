//! The Boa backend (`engine-boa`, dc-0oju0): a pure-Rust engine, one context per add-in.
//!
//! Boa 0.22 has loop-iteration, recursion and stack limits but no heap ceiling and no wall-clock
//! interrupt, so this backend cannot honour [`ExecLimits`]. Coordinator decision 2026-12-02: it
//! runs only when the macro-security policy is Unguarded (`calc-addin-host` refuses it under
//! Guarded with a typed reason). Here `ExecLimits::time` and `heap_bytes` are not enforced; a
//! loop-iteration and a recursion limit stop the common runaways with an execution diagnostic,
//! and decoded results are still bounded by `heap_bytes`. The guest has no I/O, no module loader
//! and no host bridge.

use crate::office_api::OFFICE_API;
use crate::{
    Dimensionality, ExecLimits, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError,
    JsInvocation,
};
use boa_engine::{
    Context, JsError, JsObject, JsResult, JsString, JsValue, Module, Source, js_string,
    object::builtins::{JsFunction, JsPromise},
    object::ObjectInitializer,
    property::Attribute,
};
use calc_value::{
    ArrayShape, CalcArray, CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText,
    MAX_COLUMNS, MAX_ROWS, WorksheetErrorCode as W,
};

/// Loop iterations one script or call may run before Boa throws.
const LOOP_LIMIT: u64 = 50_000_000;
/// Guest call depth before Boa throws.
const RECURSION_LIMIT: usize = 400;

/// One add-in's Boa context. Unguarded policy only; see the module note.
pub struct Boa {
    limits: ExecLimits,
    realm: Option<Realm>,
}

struct Realm {
    context: Context,
    helpers: JsObject,
}

impl std::fmt::Debug for Boa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Boa")
            .field("limits", &self.limits)
            .field("loaded", &self.realm.is_some())
            .finish()
    }
}

impl Boa {
    /// Create an unloaded configuration. The limits bound decoded results only.
    pub fn new(limits: ExecLimits) -> Self {
        Self {
            limits,
            realm: None,
        }
    }
}

fn registration(error: impl std::fmt::Display) -> JsHostError {
    JsHostError::Registration(error.to_string())
}

fn is_limit(error: &JsError, _context: &mut Context) -> bool {
    // Boa's loop and recursion limits are uncatchable engine errors displayed as "RuntimeLimitError".
    error.to_string().contains("RuntimeLimitError")
}

fn helper(context: &mut Context, helpers: &JsObject, name: &str) -> JsResult<JsFunction> {
    let value = helpers.get(JsString::from(name), context)?;
    value
        .as_object()
        .and_then(JsFunction::from_object)
        .ok_or_else(|| conversion(context, "missing helper"))
}

fn conversion(_context: &mut Context, message: &'static str) -> JsError {
    JsError::from_opaque(JsValue::from(JsString::from(message)))
}

impl JsEngine for Boa {
    fn load_module(&mut self, id: &str, source: &str) -> Result<(), JsHostError> {
        if self.realm.is_some() {
            return Err(JsHostError::Registration(
                "one script per add-in runtime".into(),
            ));
        }
        if self.limits.heap_bytes == 0 || source.len() > self.limits.heap_bytes {
            return Err(JsHostError::Registration(
                "script exceeds the JavaScript heap limit".into(),
            ));
        }
        let mut context = Context::default();
        context.runtime_limits_mut().set_loop_iteration_limit(LOOP_LIMIT);
        context.runtime_limits_mut().set_recursion_limit(RECURSION_LIMIT);
        let helpers = context
            .eval(Source::from_bytes(OFFICE_API))
            .map_err(registration)?
            .as_object()
            .ok_or_else(|| registration("office helpers"))?;
        if id.ends_with(".mjs") {
            let outcome = Module::parse(Source::from_bytes(source), None, &mut context)
                .and_then(|module| {
                    let promise = module.load_link_evaluate(&mut context);
                    context.run_jobs()?;
                    Ok(promise)
                });
            match outcome {
                Err(error) => return Err(load_failure(error, &mut context)),
                Ok(promise) => match promise.state() {
                    boa_engine::builtins::promise::PromiseState::Fulfilled(_) => {}
                    boa_engine::builtins::promise::PromiseState::Rejected(error) => {
                        return Err(load_failure(JsError::from_opaque(error), &mut context));
                    }
                    boa_engine::builtins::promise::PromiseState::Pending => {
                        return Err(JsHostError::Deferred {
                            reason: "asynchronous JavaScript module initialization",
                            owner: "dc-26wtr.6",
                        });
                    }
                },
            }
        } else if let Err(error) = context.eval(Source::from_bytes(source)) {
            return Err(load_failure(error, &mut context));
        }
        let seal = helper(&mut context, &helpers, "seal").map_err(registration)?;
        seal.call(&JsValue::undefined(), &[], &mut context)
            .map_err(registration)?;
        self.realm = Some(Realm { context, helpers });
        Ok(())
    }

    fn register_functions(&mut self, metadata: &FunctionsMetadata) -> Result<(), JsHostError> {
        let realm = self
            .realm
            .as_mut()
            .ok_or_else(|| JsHostError::Registration("load the script first".into()))?;
        let has = helper(&mut realm.context, &realm.helpers, "has").map_err(registration)?;
        for spec in &metadata.functions {
            let id = JsValue::from(JsString::from(spec.id.to_ascii_uppercase().as_str()));
            let found = has
                .call(&JsValue::undefined(), &[id], &mut realm.context)
                .map_err(registration)?;
            if found.as_boolean() != Some(true) {
                return Err(JsHostError::Registration(format!(
                    "{} has no CustomFunctions.associate entry",
                    spec.id
                )));
            }
        }
        Ok(())
    }

    fn invoke_sync(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> Result<CalcValue, JsHostError> {
        let output_bytes = self.limits.heap_bytes;
        let realm = self
            .realm
            .as_mut()
            .ok_or_else(|| JsHostError::Registration("load the script first".into()))?;
        let mut bridge = Bridge {
            context: &mut realm.context,
            helpers: realm.helpers.clone(),
            output_bytes,
        };
        match bridge.invoke(spec, arguments, invocation) {
            Ok(result) => result,
            Err(error) => {
                if is_limit(&error, bridge.context) {
                    return Err(JsHostError::Execution(
                        "JavaScript loop or recursion limit reached".into(),
                    ));
                }
                Err(JsHostError::Execution(
                    "JavaScript execution failed".into(),
                ))
            }
        }
    }
}

fn load_failure(error: JsError, context: &mut Context) -> JsHostError {
    if is_limit(&error, context) {
        return JsHostError::Registration("JavaScript loop or recursion limit reached".into());
    }
    JsHostError::Registration(error.to_string())
}

struct Bridge<'a> {
    context: &'a mut Context,
    helpers: JsObject,
    output_bytes: usize,
}

impl Bridge<'_> {
    fn call(&mut self, name: &str, args: &[JsValue]) -> JsResult<JsValue> {
        let function = helper(self.context, &self.helpers.clone(), name)?;
        function.call(&JsValue::undefined(), args, self.context)
    }

    fn invoke(
        &mut self,
        spec: &FunctionSpec,
        arguments: &[JsArgument],
        invocation: &JsInvocation,
    ) -> JsResult<Result<CalcValue, JsHostError>> {
        let id = JsValue::from(JsString::from(spec.id.to_ascii_uppercase().as_str()));
        let function = self
            .call("lookup", &[id])?
            .as_object()
            .and_then(JsFunction::from_object)
            .ok_or_else(|| conversion(self.context, "function is not associated"))?;
        let mut args = Vec::with_capacity(arguments.len() + 1);
        for argument in arguments {
            args.push(match argument {
                JsArgument::Value(value) => self.input(value, true)?,
                JsArgument::Repeating(values) => {
                    let array = self.call("newArray", &[])?;
                    for (i, value) in values.iter().enumerate() {
                        let element = self.input(value, true)?;
                        self.call("put", &[array.clone(), JsValue::from(i as u32), element])?;
                    }
                    array
                }
            });
        }
        args.push(self.invocation(invocation)?);
        let value = match function.call(&JsValue::undefined(), &args, self.context) {
            Ok(value) => value,
            Err(error) => {
                if is_limit(&error, self.context) {
                    return Err(error);
                }
                let thrown = error.into_opaque(self.context)?;
                return Ok(match self.returned_error(&thrown)? {
                    Some(code) => Ok(CalcValue::error(code)),
                    None => Err(JsHostError::Execution(
                        "JavaScript threw an exception".into(),
                    )),
                });
            }
        };
        if value
            .as_object()
            .is_some_and(|object| JsPromise::from_object(object).is_ok())
        {
            return Ok(Err(JsHostError::Deferred {
                reason: "JavaScript custom functions that return a Promise",
                owner: "dc-26wtr.6",
            }));
        }
        self.output(value, spec.result.dimensionality).map(Ok)
    }

    fn invocation(&mut self, data: &JsInvocation) -> JsResult<JsValue> {
        let object = ObjectInitializer::new(self.context)
            .property(
                js_string!("functionName"),
                JsString::from(data.function_name.as_str()),
                Attribute::all(),
            )
            .property(js_string!("isInValuePreview"), false, Attribute::all())
            .build();
        if let Some(address) = &data.address {
            object.set(
                js_string!("address"),
                JsString::from(address.as_str()),
                true,
                self.context,
            )?;
        }
        if let Some(addresses) = &data.parameter_addresses {
            let array = self.call("newArray", &[])?;
            for (index, address) in addresses.iter().enumerate() {
                let value = match address {
                    Some(text) => JsValue::from(JsString::from(text.as_str())),
                    None => JsValue::undefined(),
                };
                self.call("put", &[array.clone(), JsValue::from(index as u32), value])?;
            }
            object.set(js_string!("parameterAddresses"), array, true, self.context)?;
        }
        Ok(object.into())
    }

    fn input(&mut self, value: &CalcValue, may_be_matrix: bool) -> JsResult<JsValue> {
        Ok(match value.core_ref() {
            CoreRef::Number(n) => JsValue::from(n),
            CoreRef::Logical(b) => JsValue::from(b),
            CoreRef::Empty | CoreRef::Missing => JsValue::null(),
            CoreRef::Text(text) => {
                JsValue::from(JsString::from(&text.utf16_code_units().to_vec()[..]))
            }
            CoreRef::Error(code) => self.call(
                "makeError",
                &[JsValue::from(JsString::from(code.excel_spelling()))],
            )?,
            CoreRef::Array(array) if may_be_matrix => {
                let outer = self.call("newArray", &[])?;
                for i in 0..array.shape().rows {
                    let row = array.row_slice(i).expect("row in bounds");
                    let inner = self.call("newArray", &[])?;
                    for (j, cell) in row.iter().enumerate() {
                        let element = self.input(cell, false)?;
                        self.call("put", &[inner.clone(), JsValue::from(j as u32), element])?;
                    }
                    self.call("put", &[outer.clone(), JsValue::from(i as u32), inner])?;
                }
                outer
            }
            _ => return Err(conversion(self.context, "expected a scalar worksheet value")),
        })
    }

    fn output(&mut self, value: JsValue, shape: Dimensionality) -> JsResult<CalcValue> {
        let is_array = self.call("isArray", std::slice::from_ref(&value))?;
        if is_array.as_boolean() == Some(true) && shape == Dimensionality::Matrix {
            return self.matrix(value);
        }
        self.scalar(value)
    }

    fn length(&mut self, array: &JsValue) -> JsResult<u32> {
        let length = self.call("length", std::slice::from_ref(array))?;
        let n = length.as_number().unwrap_or(f64::NAN);
        if n.is_finite() && n >= 0. && n <= f64::from(u32::MAX) {
            Ok(n as u32)
        } else {
            Err(conversion(self.context, "invalid array length"))
        }
    }

    fn matrix(&mut self, array: JsValue) -> JsResult<CalcValue> {
        let rows = self.length(&array)?;
        if rows == 0 {
            return Ok(CalcValue::error(W::Calc));
        }
        if rows > MAX_ROWS {
            return Err(conversion(self.context, "matrix exceeds Excel's row limit"));
        }
        let mut cells = Vec::new();
        let mut cols = 0;
        for i in 0..rows {
            let row = self.call("at", &[array.clone(), JsValue::from(i)])?;
            if self.call("isArray", std::slice::from_ref(&row))?.as_boolean() != Some(true) {
                return Err(conversion(self.context, "matrix row is not an array"));
            }
            let width = self.length(&row)?;
            if i == 0 {
                cols = width;
                if cols == 0 || cols > MAX_COLUMNS {
                    return Err(conversion(self.context, "invalid matrix width"));
                }
            }
            if cols != width {
                return Err(conversion(self.context, "matrix rows differ in length"));
            }
            for j in 0..cols {
                let cell = self.call("at", &[row.clone(), JsValue::from(j)])?;
                cells.push(self.scalar(cell)?);
            }
        }
        let shape = ArrayShape {
            rows: rows as usize,
            cols: cols as usize,
        };
        CalcArray::new(shape, cells)
            .map(CalcValue::array)
            .ok_or_else(|| conversion(self.context, "invalid matrix"))
    }

    fn scalar(&mut self, value: JsValue) -> JsResult<CalcValue> {
        self.charge(size_of::<CalcValue>())?;
        if let Some(n) = value.as_number() {
            return Ok(if n.is_finite() {
                CalcValue::number(n)
            } else {
                CalcValue::error(W::Num)
            });
        }
        if let Some(logical) = value.as_boolean() {
            return Ok(CalcValue::logical(logical));
        }
        if let Some(text) = value.as_string() {
            if text.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS as usize {
                return Err(conversion(self.context, "text exceeds Excel's cell limit"));
            }
            let units = text.to_vec();
            self.charge(units.len() * 2)?;
            return Ok(CalcValue::text(ExcelText::from_utf16_code_units(units)));
        }
        if value.is_null_or_undefined() {
            return Ok(CalcValue::empty());
        }
        if let Some(code) = self.returned_error(&value)? {
            return Ok(CalcValue::error(code));
        }
        Err(conversion(self.context, "expected a scalar worksheet result"))
    }

    fn returned_error(&mut self, value: &JsValue) -> JsResult<Option<W>> {
        let code = self.call("errorCode", std::slice::from_ref(value))?;
        let Some(code) = code.as_string() else {
            return Ok(None);
        };
        Ok(match code.to_std_string_escaped().as_str() {
            "#NULL!" => Some(W::Null),
            "#DIV/0!" => Some(W::Div0),
            "#VALUE!" => Some(W::Value),
            "#REF!" => Some(W::Ref),
            "#NAME?" => Some(W::Name),
            "#NUM!" => Some(W::Num),
            "#N/A" => Some(W::NA),
            _ => None,
        })
    }

    fn charge(&mut self, bytes: usize) -> JsResult<()> {
        match self.output_bytes.checked_sub(bytes) {
            Some(left) => {
                self.output_bytes = left;
                Ok(())
            }
            None => Err(conversion(
                self.context,
                "result exceeds the custom function memory limit",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: Boa runs in a native context.
    #[test]
    fn runaway_loops_stop_with_a_diagnostic_not_a_hang() {
        let mut engine = Boa::new(ExecLimits::default());
        assert!(matches!(
            engine.load_module("spin", "for (;;) {}"),
            Err(JsHostError::Registration(message)) if message.contains("limit")
        ));
        let mut engine = Boa::new(ExecLimits::default());
        engine
            .load_module("ok", "CustomFunctions.associate('SPIN', () => { for (;;) {} })")
            .unwrap();
        let spec = crate::FunctionSpec {
            id: "SPIN".into(),
            name: "SPIN".into(),
            description: String::new(),
            help_url: None,
            parameters: Vec::new(),
            result: crate::FunctionResult {
                description: String::new(),
                dimensionality: Dimensionality::Scalar,
            },
            options: crate::FunctionOptions::default(),
        };
        assert!(matches!(
            engine.invoke_sync(&spec, &[], &JsInvocation::default()),
            Err(JsHostError::Execution(message)) if message.contains("limit")
        ));
    }
}
