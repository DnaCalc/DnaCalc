//! Application.OnTime callbacks belong to the runtime of the workbook that schedules them.
use super::{HostRuntime, Reply, WorkbookAutomation};
use calc_object_model::{AutoError, AutoValue, Call, ObjectRef, geometry};
use std::{cell::RefCell, collections::BTreeMap};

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
}

struct Job {
    procedure: String,
    expires: Option<f64>,
}

impl HostRuntime {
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
        let runtime = self.runtime();
        let scheduler = &runtime.scheduled_macros;
        let now = scheduler.now().ok_or_else(|| {
            AutoError::not_modelled("Application.OnTime without a local clock", OWNER)
        })?;
        let requested = date_serial(call.arg(0))?;
        let due = dispatch_time(requested, now).round() as i64;
        let key = (due, meta.workbook, procedure.to_ascii_lowercase());
        let schedule = call.arg(3).is_missing() || geometry::boolean(call.arg(3))?;
        let mut jobs = scheduler.jobs.borrow_mut();
        if schedule {
            let expires = if call.arg(2).is_missing() {
                None
            } else {
                Some(dispatch_time(date_serial(call.arg(2))?, now))
            };
            jobs.insert(key, Job { procedure, expires });
        } else {
            let removed = jobs.remove(&key).is_some()
                || (requested < 1.0
                    && jobs
                        .remove(&(due - SECONDS_PER_DAY as i64, key.1, key.2))
                        .is_some());
            if !removed {
                return Err(AutoError::excel(1004, "The scheduled macro was not found"));
            }
        }
        Ok(AutoValue::Empty)
    }
}

fn date_serial(value: &AutoValue) -> Result<f64, AutoError> {
    let serial = match value {
        AutoValue::Date(value) | AutoValue::R8(value) => *value,
        AutoValue::R4(value) => f64::from(*value),
        AutoValue::I2(value) => f64::from(*value),
        AutoValue::I4(value) => f64::from(*value),
        _ => return Err(geometry::type_mismatch()),
    };
    if !(0.0..END_OF_CALENDAR).contains(&serial) {
        return Err(AutoError::excel(1004, "Invalid Application.OnTime date"));
    }
    Ok(serial)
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
