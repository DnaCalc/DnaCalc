use crate::{
    DataType, Dimensionality, FunctionSpec, FunctionsMetadata, JsArgument, JsEngine, JsHostError,
    JsInvocation, JsStart, JsStreams, Parameter, streams,
};
use calc_fml::{CallableDescriptor, CallableParameter, CallableProvider, CallableTable};
use calc_func::{UserFunction, UserFunctionContext, UserFunctionInvocation, UserFunctionStep, UserInvocationFrame, new_async_request};
use calc_value::{CalcArray, CalcValue, CellKey, CoreRef, GridArea, WorksheetErrorCode as W};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

pub(crate) type Engine = RefCell<Box<dyn JsEngine>>;

/// A loaded add-in. Dropping the owner revokes its callables, including previously published tables.
#[derive(Debug)]
pub struct JsAddin {
    engine: Rc<Engine>,
    table: CallableTable,
    streams: Option<Rc<JsStreams>>,
}

impl JsAddin {
    /// Load source and publish every association atomically, after the owning host permits execution. A
    /// streaming function is then a typed refusal; [`Self::load_with_streams`] runs it.
    pub fn load(
        engine: Box<dyn JsEngine>,
        module_id: &str,
        source: &str,
        metadata: &FunctionsMetadata,
    ) -> Result<Self, JsHostError> {
        Self::load_into(engine, module_id, source, metadata, None)
    }

    /// As [`Self::load`], for a program that connects `streams` to its workbooks and moves their values.
    pub fn load_with_streams(
        engine: Box<dyn JsEngine>,
        module_id: &str,
        source: &str,
        metadata: &FunctionsMetadata,
        streams: Rc<JsStreams>,
    ) -> Result<Self, JsHostError> {
        Self::load_into(engine, module_id, source, metadata, Some(streams))
    }

    fn load_into(
        mut engine: Box<dyn JsEngine>,
        module_id: &str,
        source: &str,
        metadata: &FunctionsMetadata,
        streams: Option<Rc<JsStreams>>,
    ) -> Result<Self, JsHostError> {
        metadata.validate()?;
        engine.load_module(module_id, source)?;
        engine.register_functions(metadata)?;
        let engine = Rc::new(RefCell::new(engine));
        let mut table = CallableTable::new();
        for spec in &metadata.functions {
            let name = metadata.worksheet_name(spec);
            let descriptor = CallableDescriptor {
                name: name.clone(),
                origin: format!("Office.js {}", metadata.namespace),
                description: spec.description.clone(),
                help_topic: spec.help_url.clone().unwrap_or_default(),
                volatile: spec.options.volatile,
                asynchronous: spec.options.stream || spec.options.cancelable,
                parameters: spec
                    .parameters
                    .iter()
                    .map(|parameter| CallableParameter {
                        name: parameter.name.clone(),
                        description: parameter.description.clone(),
                        optional: parameter.optional,
                        repeats: parameter.repeating,
                    })
                    .collect(),
                ..CallableDescriptor::default()
            };
            table
                .register_provider(
                    CallableProvider::JavaScript,
                    None,
                    &name,
                    Rc::new(JsCallable {
                        engine: Rc::downgrade(&engine),
                        name: name.clone(),
                        spec: spec.clone(),
                        allow_any_errors: metadata.allow_error_for_data_type_any,
                        streams: streams.clone(),
                    }),
                    Some(descriptor),
                )
                .map_err(JsHostError::Registration)?;
        }
        Ok(Self {
            engine,
            table,
            streams,
        })
    }

    /// Merge these registrations into the application's ordinary `CallableTable`.
    pub fn callables(&self) -> &CallableTable {
        &self.table
    }

    /// The results of functions that returned a Promise, for the calls that wait under these requests. A
    /// Promise that was rejected without a `CustomFunctions.Error` gives #VALUE!. The values of streaming
    /// functions go to the [`JsStreams`].
    pub fn take_settled(&self) -> Vec<(u64, CalcValue)> {
        let Ok(mut engine) = self.engine.try_borrow_mut() else { return Vec::new() };
        let value = |result: Result<CalcValue, JsHostError>| result.unwrap_or_else(|_| CalcValue::error(W::Value));
        let mut settled = engine.take_settled().into_iter().map(|settled| (settled.request, value(settled.result))).collect();
        if let Some(streams) = &self.streams {
            streams.take_values(&mut settled);
        }
        settled
    }
}

#[derive(Debug)]
struct JsCallable {
    engine: Weak<Engine>,
    name: String,
    spec: FunctionSpec,
    allow_any_errors: bool,
    streams: Option<Rc<JsStreams>>,
}

impl JsCallable {
    fn invoke(
        &self,
        args: &[CalcValue],
        invocation: &JsInvocation,
        request: Option<u64>,
    ) -> Result<JsStart, JsHostError> {
        for (flag, reason, owner) in [
            (
                self.spec.options.stream && request.is_none(),
                "streaming JavaScript custom functions",
                "dc-26wtr.7",
            ),
            (
                self.spec.options.cancelable && request.is_none(),
                "cancelable JavaScript custom functions",
                "dc-26wtr.6",
            ),
        ] {
            if flag {
                return Err(JsHostError::Deferred { reason, owner });
            }
        }
        let engine = self
            .engine
            .upgrade()
            .ok_or_else(|| JsHostError::Execution("the add-in was unloaded".into()))?;
        let mut input = args.iter();
        let mut prepared = Vec::with_capacity(self.spec.parameters.len());
        for parameter in &self.spec.parameters {
            let packed = if parameter.repeating {
                input
                    .by_ref()
                    .map(|arg| self.prepare(parameter, Some(arg)))
                    .collect::<Result<Vec<_>, _>>()
                    .map(JsArgument::Repeating)
            } else {
                self.prepare(parameter, input.next()).map(JsArgument::Value)
            };
            match packed {
                Ok(argument) => prepared.push(argument),
                Err(code) => return Ok(JsStart::Value(CalcValue::error(code))),
            }
        }
        if input.next().is_some() {
            return Ok(JsStart::Value(CalcValue::error(W::Value)));
        }
        let mut engine =
            engine.try_borrow_mut().map_err(|_| JsHostError::Execution("reentrant custom function call".into()))?;
        match request {
            Some(request) => engine.invoke_async(&self.spec, &prepared, invocation, request),
            None => engine.invoke_sync(&self.spec, &prepared, invocation).map(JsStart::Value),
        }
    }

    /// Call the function to its end. A Promise is then a typed refusal.
    fn invoke_now(&self, args: &[CalcValue], invocation: &JsInvocation) -> Result<CalcValue, JsHostError> {
        match self.invoke(args, invocation, None)? {
            JsStart::Value(value) => Ok(value),
            JsStart::Pending => unreachable!("a synchronous call has no request to wait under"),
        }
    }

    /// The values and the invocation information the function gets from the calling formula.
    fn gather(
        &self,
        args: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<(Vec<CalcValue>, JsInvocation), String> {
        let mut invocation = self.invocation();
        if self.spec.options.requires_address {
            let cell = context
                .caller()
                .ok_or("custom function needs a worksheet caller")?;
            invocation.address = Some(area_address(context, GridArea::cell(cell))?);
        }
        if self.spec.options.requires_parameter_addresses {
            invocation.parameter_addresses = Some(
                args.iter()
                    .map(|arg| {
                        let Some(reference) = arg.as_reference() else {
                            return Ok(None);
                        };
                        if let [area] = reference.areas() {
                            area_address(context, *area).map(Some)
                        } else {
                            Err(context.refuse_by(
                                "Office.js addresses for discontiguous or 3-D references",
                                "dc-17spk.22",
                            ))
                        }
                    })
                    .collect::<Result<_, _>>()?,
            );
        }
        if self.spec.options.volatile {
            context.set_volatile(true);
        }
        let args = args
            .iter()
            .map(|argument| match argument.as_reference() {
                Some(reference) => context.argument_values_of(reference),
                None => Ok(argument.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((args, invocation))
    }

    fn prepare(&self, parameter: &Parameter, argument: Option<&CalcValue>) -> Result<CalcValue, W> {
        let Some(argument) = argument.filter(|value| !value.is_missing()) else {
            return if parameter.optional || parameter.repeating {
                Ok(CalcValue::missing())
            } else {
                Err(W::Value)
            };
        };
        if parameter.dimensionality == Dimensionality::Scalar {
            self.validate_cell(parameter, argument)?;
            return Ok(argument.clone());
        }
        match argument.as_array() {
            Some(array) => {
                for cell in array.iter_row_major() {
                    self.validate_cell(parameter, cell)?;
                }
                Ok(argument.clone())
            }
            None => {
                self.validate_cell(parameter, argument)?;
                Ok(CalcValue::array(CalcArray::from_scalar(argument.clone())))
            }
        }
    }

    fn validate_cell(&self, param: &Parameter, value: &CalcValue) -> Result<(), W> {
        let data_type = match value.core_ref() {
            CoreRef::Empty | CoreRef::Missing => return Ok(()),
            CoreRef::Error(code) => {
                return if param.data_type == DataType::Any && self.allow_any_errors {
                    Ok(())
                } else {
                    Err(code)
                };
            }
            CoreRef::Number(_) => DataType::Number,
            CoreRef::Logical(_) => DataType::Boolean,
            CoreRef::Text(_) => DataType::String,
            CoreRef::Reference(_) | CoreRef::Array(_) => return Err(W::Value),
        };
        if param.data_type == DataType::Any || param.data_type == data_type {
            Ok(())
        } else {
            Err(W::Value)
        }
    }

    /// Whether a call of this function may wait for a Promise.
    fn waits(&self) -> bool {
        (!self.spec.options.stream || self.streams.is_some())
            && self.engine.upgrade().is_some_and(|engine| engine.try_borrow().is_ok_and(|it| it.waits_for_promises()))
    }

    fn invocation(&self) -> JsInvocation {
        JsInvocation {
            function_name: self.name.clone(),
            ..JsInvocation::default()
        }
    }
}

impl UserFunction for JsCallable {
    fn always_beyond_arguments(&self) -> Option<calc_func::BeyondArguments> {
        let options = &self.spec.options;
        if options.stream {
            Some(calc_func::BeyondArguments::LiveData)
        } else {
            options.volatile.then_some(calc_func::BeyondArguments::Volatile)
        }
    }

    /// Custom functions run at the same time in Excel: one that waits for its Promise holds up no other.
    fn allows_concurrent_async(&self) -> bool {
        self.waits()
    }

    fn call(&self, args: &[CalcValue]) -> Result<CalcValue, String> {
        if self.spec.options.requires_address || self.spec.options.requires_parameter_addresses {
            return Err("custom function needs a worksheet address context".into());
        }
        self.invoke_now(args, &self.invocation())
            .map_err(|e| e.to_string())
    }

    fn call_with_context(
        &self,
        args: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let (args, invocation) = self.gather(args, context)?;
        self.invoke_now(&args, &invocation).map_err(|error| told(error, context))
    }

    /// A function says that it is asynchronous only by returning a Promise, so an engine that can wait for one
    /// starts every function here.
    fn begin_call(
        &self,
        args: &[CalcValue],
        frame: UserInvocationFrame,
        context: &mut dyn UserFunctionContext,
    ) -> Result<Option<Box<dyn UserFunctionInvocation>>, String> {
        if !self.waits() {
            return Ok(None);
        }
        let (args, invocation) = self.gather(args, context)?;
        if let (true, Some(streams)) = (self.spec.options.stream, &self.streams) {
            let topic = streams::topic(&self.engine, &self.name, &invocation, &args);
            let call = streams.read(topic, &self.engine, frame.full_calculation, |request| self.invoke(&args, &invocation, Some(request)));
            return Ok(Some(call.map_err(|error| told(error, context))?));
        }
        let request = new_async_request();
        let call = match self.invoke(&args, &invocation, Some(request)).map_err(|error| told(error, context))? {
            JsStart::Value(value) => StartedCall { value: Some(value), waiting: None },
            JsStart::Pending => StartedCall { value: None, waiting: Some((request, self.engine.clone())) },
        };
        Ok(Some(Box::new(call)))
    }
}

fn told(error: JsHostError, context: &mut dyn UserFunctionContext) -> String {
    match error {
        JsHostError::Deferred { reason, owner } => context.refuse_by(reason, owner),
        error => error.to_string(),
    }
}

/// A call that has started. Dropped while it waits, because its formula was calculated anew, edited or
/// removed, it cancels the function.
#[derive(Debug)]
pub(crate) struct StartedCall {
    pub(crate) value: Option<CalcValue>,
    pub(crate) waiting: Option<(u64, Weak<Engine>)>,
}

impl UserFunctionInvocation for StartedCall {
    fn resume(&mut self, context: &mut dyn UserFunctionContext, _quantum: u64) -> Result<UserFunctionStep, String> {
        if let Some(value) = self.value.take() {
            return Ok(UserFunctionStep::Complete(value));
        }
        let request = self.waiting.as_ref().ok_or("the custom function has already answered")?.0;
        Ok(match context.take_async_result(request) {
            Some(value) => {
                self.waiting = None;
                UserFunctionStep::Complete(value)
            }
            None => UserFunctionStep::Awaiting { request },
        })
    }
}

impl Drop for StartedCall {
    fn drop(&mut self) {
        if let Some((request, engine)) = self.waiting.take()
            && let Some(engine) = engine.upgrade()
            && let Ok(mut engine) = engine.try_borrow_mut()
        {
            engine.cancel(request);
        }
    }
}

fn area_address(context: &mut dyn UserFunctionContext, area: GridArea) -> Result<String, String> {
    let sheet = calc_fml::reference::format_sheet_qualifier(&context.sheet_name(area.sheet())?);
    let a1 = |cell: CellKey| {
        format!(
            "{}{}",
            calc_fml::reference::column_letters(cell.column()),
            cell.row()
        )
    };
    let first = a1(area.first());
    Ok(if area.first() == area.last() {
        format!("{sheet}!{first}")
    } else {
        format!("{sheet}!{first}:{}", a1(area.last()))
    })
}
