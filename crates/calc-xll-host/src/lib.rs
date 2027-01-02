//! Native XLL adapter. The application exports MdCallBack12 and calls [`dispatch`].
//! Formula parsing, binding and evaluation remain in CalcFml through UserFunctions.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-xll-host is native-only");
#[cfg(not(target_pointer_width = "64"))]
compile_error!("calc-xll-host needs a 64-bit system");
#[cfg(not(any(windows, unix)))]
compile_error!("calc-xll-host needs Windows or Unix");

mod call;
mod callback_abi;
mod callbacks;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod dotnet;
#[cfg(windows)]
pub use dotnet::prepare_com_library;
mod international;
#[cfg(windows)]
pub use international::{
    windows_24_hour_clock, windows_currency, windows_region, windows_separators, windows_short_date,
    windows_time_leading_zero,
};
mod region;
pub use region::Region;
mod invoke;
mod grid;
mod native;
mod old;
pub mod rtd;
pub mod stage;
mod sys;
#[cfg(windows)]
pub use sys::end_process;
mod worker;
pub use calc_fml::reference::format_workbook_sheet_qualifier;
pub use calc_func::UserCallableIdentity as RtdProvider;
pub use calc_func::{RtdConnection, RtdConnector, RtdLease, TopicKey};
pub use calc_xll_abi::error_number;
pub use callbacks::{dispatch, md_callback12, post_macro12};
pub use calc_xll_values::{LATER_WORKSHEET_FUNCTIONS, MacroWorkbook, RegistrationDocs};
pub use native::{AsyncReturn, RegistrationInfo, RunningVba, ShownWorkbook, XllHost};

/// The handle of the running program: `Application.Hinstance`, and what `xlGetInst` gives an add-in.
pub fn program_instance() -> usize {
    sys::process_instance()
}
pub use rtd::{RtdClient, RtdInput, RtdNotices, RtdServerObject, RtdServerSource, RtdServers};
pub use stage::{ArgumentCrossing, CallOutcome, CallTrace, CallbackCrossing, ResultRelease};
/// Where XLC_MESSAGE status text goes: the composition root implements it over the runtime's
/// `AppCommand::SetStatusBar`, so the one status bar is the runtime's. `None` restores Excel's own text.
pub trait StatusSink {
    fn set_status_bar(&self, text: Option<String>);
}
/// Answers `xlAbort` for a worksheet function: whether the person pressed Esc. The argument says that a later call hears of
/// it too.
pub type EscapeWatch = dyn Fn(bool) -> bool;
/// The owning workbook profile for a registered macro's xlSet callback.
pub type XlSetHandler =
    dyn Fn(&calc_value::ReferenceLike, Option<&calc_value::CalcValue>) -> Result<(), String>;
/// The owning workbook dispatch for a registered macro's measured Excel command callbacks.
pub type XlcHandler =
    dyn Fn(i32, &[calc_value::CalcValue]) -> Result<Option<calc_value::CalcValue>, (i32, String)>;
/// What answers a worksheet function's `xlDnaObject`. `None` when it knows no workbook that calculates.
pub type FunctionObjectHandler = dyn Fn(&[calc_value::CalcValue]) -> Option<calc_value::CalcValue>;
/// What calculates the worksheet functions that a registered macro calls (`xlfSum`), by their names.
pub type WorksheetHandler =
    dyn Fn(&str, &[calc_value::CalcValue]) -> Result<calc_value::CalcValue, String>;
/// Whether a function or a topic that gives `value` still waits for its answer.
pub(crate) fn no_answer_yet(value: &calc_value::CalcValue) -> bool {
    use calc_value::{CoreRef, WorksheetErrorCode as Code};
    matches!(value.core_ref(), CoreRef::Error(Code::NA | Code::GettingData))
}
/// Owning-STA RTD service; worksheet results require admitted input reads. A topic is Excel's
/// identity (ProgID, server, strings): the service shares one connection among every caller.
pub trait RtdService {
    /// Join (or start) the connection of `topic` for `caller`. Returns its lease: the
    /// connection incarnation, never reused.
    fn subscribe(
        &self,
        caller: calc_value::CellKey,
        topic: &calc_func::TopicKey,
    ) -> Result<calc_func::RtdLease, String>;
    /// The exact ConnectData observation while it still awaits owner admission.
    /// This is a provisional C API return, not a certified worksheet input. The
    /// context still records its old/missing cut and normal admission invalidates it.
    fn initial_value(
        &self,
        _topic: &calc_func::TopicKey,
        _lease: calc_func::RtdLease,
    ) -> Option<(u64, calc_value::CalcValue)> {
        None
    }
    fn close(&self) -> Result<(), String>;
    fn subscriptions(&self, caller: calc_value::CellKey) -> Vec<calc_func::RtdLease>;
    /// Recover only the inputs of this completed call when native code returns
    /// from its own cache without another xlfRtd callback. New leases
    /// still need an ordinary admitted input read before publishing that result.
    fn cached_call_inputs(
        &self,
        _provider: RtdProvider,
        _caller: calc_value::CellKey,
        _arguments: &[calc_value::CalcValue],
    ) -> Result<Vec<(calc_func::TopicKey, calc_func::RtdLease)>, String> {
        Ok(Vec::new())
    }
    /// Record one completed native call. The owner reconciles the union of calls
    /// in a committed producing certificate, after the whole evaluation finishes.
    /// `waits`: its result says that the answer comes later ([`no_answer_yet`]).
    fn finish_call(
        &self,
        _provider: RtdProvider,
        _caller: calc_value::CellKey,
        _invocation: u64,
        _arguments: &[calc_value::CalcValue],
        _declared: &[calc_func::RtdLease],
        _inputs: &[calc_func::RtdLease],
        _waits: bool,
    ) -> Result<(), String> {
        Ok(())
    }
    /// The functions behind `providers` are withdrawn: what their calls declared keeps no topic connected.
    fn end_calls(&self, _providers: &std::collections::BTreeSet<RtdProvider>) -> Result<(), String> {
        Ok(())
    }
    /// Whether an RTD server runs, or one that failed to stop may still run.
    fn has_live_servers(&self, module: usize) -> bool;
}

#[cfg(test)]
mod tests {
    use calc_xll_abi::{FAILED, INVALID_COUNT, INVALID_OPER, XlOper12};

    /// Native-only: exercises the C API operand envelope on a thread with no active frame.
    #[test]
    fn dispatch_validates_the_operand_envelope_before_requiring_a_frame() {
        let mut output = XlOper12::number(94.25);
        let args = [std::ptr::null_mut()];

        for (count, operands, expected) in [
            (-1, std::ptr::null(), INVALID_COUNT),
            (256, std::ptr::null(), INVALID_COUNT),
            (1, std::ptr::null(), INVALID_OPER),
            // A null operand is an omitted argument, as in Excel.
            (1, args.as_ptr(), FAILED),
            (0, std::ptr::null(), FAILED),
        ] {
            assert_eq!(
                unsafe { crate::dispatch(4, count, operands, &mut output) },
                expected
            );
            assert_eq!(output.xltype, calc_xll_abi::XL_NUM);
            assert_eq!(
                unsafe { output.value.number }.to_bits(),
                94.25_f64.to_bits()
            );
        }
    }

    /// Native-only: checks the exact XLOPER12 result write shared with the Windows callback.
    #[test]
    fn callback_replies_preserve_status_and_operand_write_rules() {
        use crate::callback_abi::{CallbackReply, ResultWrite};
        use calc_xll_abi::{INVALID_FUNCTION, NOT_THREAD_SAFE, SUCCESS, XL_ERR, XL_NUM};

        let mut output = XlOper12::number(94.25);
        for status in [INVALID_COUNT, INVALID_OPER] {
            assert_eq!(
                unsafe { CallbackReply::status(status).write_result(&mut output) },
                status
            );
            assert_eq!(output.xltype, XL_NUM);
            assert_eq!(
                unsafe { output.value.number }.to_bits(),
                94.25_f64.to_bits()
            );
        }
        for status in [INVALID_FUNCTION, FAILED, NOT_THREAD_SAFE] {
            let reply = CallbackReply::status(status);
            assert!(reply.refusal.is_none());
            assert_eq!(unsafe { reply.write_result(&mut output) }, status);
            assert_eq!(output.xltype, XL_ERR);
            assert_eq!(unsafe { output.value.integer }, 15);
        }
        let reply = CallbackReply::operand(XlOper12::number(7.5));
        assert_eq!(unsafe { reply.write_result(&mut output) }, SUCCESS);
        assert_eq!(output.xltype, XL_NUM);
        assert_eq!(unsafe { output.value.number }.to_bits(), 7.5_f64.to_bits());

        let reply = CallbackReply {
            status: SUCCESS,
            write: ResultWrite::ZeroAll,
            refusal: None,
        };
        assert_eq!(unsafe { reply.write_result(&mut output) }, SUCCESS);
        let bytes = unsafe {
            std::slice::from_raw_parts(
                std::ptr::from_ref(&output).cast::<u8>(),
                std::mem::size_of::<XlOper12>(),
            )
        };
        assert!(bytes.iter().all(|&byte| byte == 0));
    }
}
