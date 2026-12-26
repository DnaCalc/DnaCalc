//! Application.OnTime callbacks belong to the runtime of the workbook that schedules them. Application.Wait goes by
//! the same clock.
use super::{HostRuntime, Reply, WorkbookAutomation};
use calc_object_model::{AutoError, AutoValue, Call, ObjectRef, geometry};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

const OWNER: &str = "dc-8mmz2";
const SECONDS_PER_DAY: f64 = 86_400.0;
const END_OF_CALENDAR: f64 = 2_958_466.0;
// Converting a date serial to seconds can put an exact second just below its integer.
const SECOND_TOLERANCE: f64 = 0.000_001;

type WallClock = Box<dyn Fn() -> Option<f64>>;

#[derive(Default)]
pub(super) struct ScheduledMacros {
    clock: RefCell<Option<WallClock>>,
    jobs: RefCell<BTreeMap<(i64, u64, String), Job>>,
    /// See [`HostRuntime::set_wait_pump`].
    pump: RefCell<Option<Rc<dyn Fn() -> bool>>>,
}

struct Job {
    procedure: String,
    expires: Option<f64>,
}

impl HostRuntime {
    /// The host's local date and time (a 1900-system serial), if it supplied a clock.
    pub fn local_time(&self) -> Option<f64> {
        self.scheduled_macros.now()
    }

    /// What keeps the application's window answering while `Application.Wait` holds this thread, and tells whether the
    /// person stops the wait. It is called again and again, and must not run anything that needs a workbook: the
    /// waiting macro may hold it.
    pub fn set_wait_pump(&self, pump: impl Fn() -> bool + 'static) {
        self.scheduled_macros.pump.replace(Some(Rc::new(pump)));
    }

    /// Let the window answer while a command of an add-in goes on. Whether the person pressed Escape in it meanwhile.
    pub(crate) fn pump_once(&self) -> bool {
        let pump = self.scheduled_macros.pump.borrow().clone();
        pump.is_some_and(|pump| pump())
    }

    /// Hold this thread for `seconds`, as Excel does in `Application.Wait`. A browser's worker cannot. A person who stops
    /// it raises the error of an interrupted macro (Microsoft Learn, Application.EnableCancelKey: error 18).
    #[cfg(not(target_arch = "wasm32"))]
    fn hold(&self, seconds: f64) -> Result<(), AutoError> {
        use std::time::{Duration, Instant};
        let (began, length) = (Instant::now(), Duration::from_secs_f64(seconds));
        let pump = self.scheduled_macros.pump.borrow().clone();
        while let Some(left) = length.checked_sub(began.elapsed()).filter(|left| !left.is_zero()) {
            match &pump {
                Some(pump) => {
                    if pump() {
                        return Err(AutoError::excel(18, "User interrupt occurred"));
                    }
                    std::thread::sleep(left.min(Duration::from_millis(10)));
                }
                None => std::thread::sleep(left),
            }
        }
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    fn hold(&self, _seconds: f64) -> Result<(), AutoError> {
        Err(AutoError::NotAvailableHere {
            capability: calc_object_model::descriptor::Need::Block,
            route: Some("DNA Calc desktop"),
            subject: "_Application.Wait".into(),
        })
    }

    /// Supply the host's local Automation date and time for VBA scheduling.
    pub fn set_scheduled_macro_clock(&self, clock: impl Fn() -> Option<f64> + 'static) {
        self.scheduled_macros.clock.replace(Some(Box::new(clock)));
    }
}

impl ScheduledMacros {
    fn now(&self) -> Option<f64> {
        self.clock.borrow().as_ref()?().filter(|value| value.is_finite())
    }

    pub(super) fn detach(&self, workbook: u64) {
        self.jobs
            .borrow_mut()
            .retain(|(_, owner, _), _| *owner != workbook);
    }

    /// See [`HostRuntime::set_time`].
    pub(super) fn set(
        &self,
        workbook: u64,
        procedure: String,
        time: f64,
        latest: Option<f64>,
        schedule: bool,
    ) -> Result<(), AutoError> {
        let now = self.now().ok_or_else(|| AutoError::not_modelled("Application.OnTime without a local clock", OWNER))?;
        for time in [Some(time), latest].into_iter().flatten() {
            if !(0.0..END_OF_CALENDAR).contains(&time) {
                return Err(AutoError::excel(1004, "Invalid Application.OnTime date"));
            }
        }
        let due = dispatch_time(time, now).round() as i64;
        let (owner, name) = (workbook, procedure.to_ascii_lowercase());
        let mut jobs = self.jobs.borrow_mut();
        if schedule {
            let expires = latest.map(|latest| dispatch_time(latest, now));
            jobs.insert((due, owner, name), Job { procedure, expires });
            return Ok(());
        }
        let key = (due, owner, name);
        let removed = jobs.remove(&key).is_some()
            || (time < 1.0 && jobs.remove(&(due - SECONDS_PER_DAY as i64, key.1, key.2)).is_some());
        if removed { Ok(()) } else { Err(AutoError::excel(1004, "The scheduled macro was not found")) }
    }

    pub(super) fn take_due(&self, ready: bool) -> Option<(u64, String)> {
        if self.jobs.borrow().is_empty() {
            return None;
        }
        let seconds = self.now()? * SECONDS_PER_DAY;
        let mut jobs = self.jobs.borrow_mut();
        jobs.retain(|_, job| {
            job.expires
                .is_none_or(|expires| seconds <= expires + SECOND_TOLERANCE)
        });
        let ((due, _, _), _) = jobs.first_key_value()?;
        if !ready || *due as f64 > seconds + SECOND_TOLERANCE {
            return None;
        }
        let ((_, workbook, _), job) = jobs.pop_first()?;
        Some((workbook, job.procedure))
    }
}

impl WorkbookAutomation {
    pub(super) fn schedule_macro(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !(2..=4).contains(&call.args.len()) {
            return Err(geometry::bad_count());
        }
        if let Some(refusal) = self.host.with_invocation(&mut |_| {
            Err(AutoError::not_modelled(
                "Application.OnTime inside a worksheet invocation",
                OWNER,
            ))
        }) {
            return refusal;
        }
        let meta = self.metadata()?;
        self.validate(target, &meta)?;
        let procedure = call
            .arg(1)
            .as_text()
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(geometry::type_mismatch)?;
        let schedule = call.arg(3).is_missing() || geometry::boolean(call.arg(3))?;
        let latest = if call.arg(2).is_missing() { None } else { Some(date_serial(call.arg(2))?) };
        self.runtime().set_time(meta.workbook, procedure, date_serial(call.arg(0))?, latest, schedule)?;
        Ok(AutoValue::Empty)
    }

    /// `Application.Wait(Time)`: True once the time has come (Microsoft Learn, Application.Wait method), at
    /// once when it is past. A time without a date is the next one of that time.
    pub(super) fn wait(&self, _: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        if let Some(refusal) = self.host.with_invocation(&mut |_| {
            Err(AutoError::not_modelled("Application.Wait inside a worksheet invocation", "dc-hgdyh"))
        }) {
            return refusal;
        }
        let now = self.runtime().local_time().or_else(|| self.host.local_time()).ok_or_else(|| {
            AutoError::not_modelled("Application.Wait without a local clock", "dc-hgdyh")
        })?;
        // What Excel 16.0 build 20625 does with these (2026-12-22, bang1 round 3).
        let failed = || AutoError::excel(1004, "Method 'Wait' of object '_Application' failed");
        let serial = match call.arg(0) {
            AutoValue::Null => return Ok(AutoValue::Bool(true)),
            AutoValue::Empty | AutoValue::Bool(false) => 0.0,
            AutoValue::Bool(true) => -1.0,
            AutoValue::Text(_) => call.arg(0).as_text()
                .and_then(|text| self.host.date_from_text(&text))
                .ok_or_else(failed)?,
            AutoValue::Error(_) => return Err(failed()),
            other => number(other).ok_or_else(geometry::type_mismatch)?,
        };
        if serial.is_nan() || serial >= END_OF_CALENDAR {
            return Err(failed());
        }
        let due = if (0.0..1.0).contains(&serial) {
            // Of today, or of tomorrow when it has gone by. The second that runs now has not.
            let today = now.floor() + serial;
            let second = (now * SECONDS_PER_DAY + SECOND_TOLERANCE).floor() / SECONDS_PER_DAY;
            if seconds_until(second, today) > 0.0 { today + 1.0 } else { today }
        } else {
            serial
        };
        let seconds = seconds_until(due, now);
        match self.host.wait_until(due, seconds) {
            Some(done) => done?,
            None if seconds > 0.0 => self.runtime().hold(seconds)?,
            None => {}
        }
        Ok(AutoValue::Bool(true))
    }
}

/// The seconds from `now` to `due`, none for a time that is past or differs only by the rounding of a date serial.
pub fn seconds_until(due: f64, now: f64) -> f64 {
    let seconds = (due - now) * SECONDS_PER_DAY;
    if seconds <= SECOND_TOLERANCE { 0.0 } else { seconds }
}

fn number(value: &AutoValue) -> Option<f64> {
    Some(match value {
        AutoValue::Date(value) | AutoValue::R8(value) => *value,
        AutoValue::R4(value) => f64::from(*value),
        AutoValue::I2(value) => f64::from(*value),
        AutoValue::I4(value) => f64::from(*value),
        _ => return None,
    })
}

fn date_serial(value: &AutoValue) -> Result<f64, AutoError> {
    number(value).ok_or_else(geometry::type_mismatch)
}

fn dispatch_time(serial: f64, now: f64) -> f64 {
    let resolved = if serial >= 1.0 {
        serial
    } else {
        let today = now.floor() + serial;
        if today < now { today + 1.0 } else { today }
    };
    resolved * SECONDS_PER_DAY
}
