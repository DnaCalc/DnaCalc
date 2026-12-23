//! The timer an application's work runs on, watched: one that Windows no longer has is started again, and
//! `DNACALC_TIMER_LOG` names a file that records it (docs/plan/INSTALLATION.md).
use crate::webview::ThreadTimer;
use std::{
    cell::{Cell, RefCell},
    fs::File,
    io::Write,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{KillTimer, SetTimer}};

/// A timer silent for this long, while its thread takes messages, is looked at.
const SILENT: Duration = Duration::from_secs(2);
/// How often the log repeats the state of a calculation that goes on.
const REPEAT: Duration = Duration::from_secs(5);

thread_local!(static PROBE_TICKED: Cell<Option<Instant>> = const { Cell::new(None) });

unsafe extern "system" fn probe_ticked(_: HWND, _: u32, _: usize, _: u32) {
    PROBE_TICKED.set(Some(Instant::now()));
}

/// A timer without a window, as the application's own was before dc-00fy5. Whatever code on this thread stops
/// such timers stops this one too. It runs only while there is a log.
struct Probe {
    id: Cell<usize>,
    milliseconds: u32,
}
impl Probe {
    fn start(milliseconds: u32) -> Self {
        let probe = Self { id: Cell::new(0), milliseconds };
        probe.restart();
        probe
    }
    fn restart(&self) {
        self.id.set(unsafe { SetTimer(std::ptr::null_mut(), 0, self.milliseconds, Some(probe_ticked)) });
        PROBE_TICKED.set(Some(Instant::now()));
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        unsafe { KillTimer(std::ptr::null_mut(), self.id.get()) };
    }
}

struct Log {
    file: RefCell<File>,
    started: Instant,
    probe: Probe,
    state: RefCell<(String, Option<Instant>)>,
}
impl Log {
    fn line(&self, text: &str) {
        // Losing a line of the log must not stop the program.
        let _ = writeln!(self.file.borrow_mut(), "{:.3} s: {text}", self.started.elapsed().as_secs_f64());
    }
}

/// A [`ThreadTimer`] and the watch over it.
pub struct TimerWatch {
    timer: ThreadTimer,
    ended: Cell<Instant>,
    log: Option<Log>,
}

impl TimerWatch {
    /// Starts the timer, and the log when `DNACALC_TIMER_LOG` names a file for it.
    pub fn start(id: usize, milliseconds: u32) -> Result<Self, String> {
        let path = std::env::var_os("DNACALC_TIMER_LOG").filter(|path| !path.is_empty());
        Self::start_with(id, milliseconds, path.as_deref().map(std::path::Path::new))
    }

    fn start_with(id: usize, milliseconds: u32, log: Option<&std::path::Path>) -> Result<Self, String> {
        let log = log
            .map(|path| {
                let file = File::options().create(true).append(true).open(path);
                file.map_err(|why| format!("DNACALC_TIMER_LOG {}: {why}", path.display()))
            })
            .transpose()?
            .map(|file| Log {
                file: RefCell::new(file),
                started: Instant::now(),
                probe: Probe::start(milliseconds),
                state: RefCell::default(),
            });
        let watch = Self { timer: ThreadTimer::start(id, milliseconds)?, ended: Cell::new(Instant::now()), log };
        if let Some(log) = &watch.log {
            log.line(&format!("process {} started; probe timer {}", std::process::id(), log.probe.id.get()));
        }
        Ok(watch)
    }

    /// One tick of the application, whose work `tick` does.
    pub fn tick(&self, tick: impl FnOnce()) {
        let (silent, began) = (self.ended.get().elapsed(), Instant::now());
        tick();
        self.ended.set(Instant::now());
        if let Some(log) = &self.log {
            if silent >= SILENT {
                log.line(&format!("the application's timer ticked after {:.1} s of silence", silent.as_secs_f64()));
            }
            if began.elapsed() >= SILENT {
                log.line(&format!("one tick took {:.1} s", began.elapsed().as_secs_f64()));
            }
        }
    }

    /// Records what the calculation is at, when that changed or some seconds went by. `state` is asked only
    /// while there is a log; an empty answer is a calculation that has ended.
    pub fn note_calculation(&self, state: impl FnOnce() -> String) {
        let Some(log) = &self.log else { return };
        let state = state();
        let mut last = log.state.borrow_mut();
        // The percentage changes all the time and waits for the next repeat.
        let kind = |text: &str| text.split(';').next().unwrap_or_default().to_owned();
        let due = !state.is_empty() && last.1.is_none_or(|at| at.elapsed() >= REPEAT);
        if kind(&state) != kind(&last.0) || due {
            log.line(&format!("calculation: {}", if state.is_empty() { "none" } else { &state }));
            *last = (state, Some(Instant::now()));
        }
    }

    /// Looks at the timers; the message loop calls it with every message. The application's timer is started
    /// again when Windows no longer has it.
    pub fn check(&self) {
        if self.ended.get().elapsed() >= SILENT {
            let silent = self.ended.replace(Instant::now()).elapsed();
            let existed = self.timer.restart();
            let text = format!(
                "the application's timer was silent for {:.1} s; {}",
                silent.as_secs_f64(),
                if existed { "Windows still had it" } else { "Windows no longer had it, and it was started again" }
            );
            if !existed {
                eprintln!("dna-calc: {text}");
            }
            if let Some(log) = &self.log {
                log.line(&text);
            }
        }
        if let Some(log) = &self.log
            && let Some(silent) = PROBE_TICKED.get().map(|at| at.elapsed()).filter(|silent| *silent >= SILENT)
        {
            let id = log.probe.id.get();
            let existed = unsafe { KillTimer(std::ptr::null_mut(), id) } != 0;
            log.probe.restart();
            log.line(&format!(
                "the probe timer without a window ({id}) was silent for {:.1} s; {}; started again as {}",
                silent.as_secs_f64(),
                if existed {
                    "Windows still had it, so the thread was busy or other code had changed it"
                } else {
                    "Windows no longer had it: other code on this thread stopped it"
                },
                log.probe.id.get()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ThreadMessage, run_message_loop};

    /// Native-only: other code on the thread stops both timers; both are started again, and the log says so.
    #[test]
    fn stopped_timers_are_started_again_and_logged() {
        const ID: usize = 7;
        let path = std::env::temp_dir().join(format!("dnacalc-timer-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let watch = TimerWatch::start_with(ID, 1, Some(&path)).unwrap();
        // Something else gives the loop messages, as the person's mouse and keys do.
        let other = ThreadTimer::start(ID + 1, 50).unwrap();
        let ticks = Cell::new(0);
        let run = |enough: &dyn Fn() -> bool| {
            let started = Instant::now();
            run_message_loop(
                || {
                    watch.check();
                    enough() || started.elapsed() > Duration::from_secs(8)
                },
                |message| {
                    if message == ThreadMessage::Timer(ID) {
                        watch.tick(|| ticks.set(ticks.get() + 1));
                        watch.note_calculation(|| "active; 40%".into());
                    }
                },
            );
            enough()
        };
        assert!(run(&|| ticks.get() >= 3));
        watch.timer.stop();
        let probe = &watch.log.as_ref().unwrap().probe;
        let stopped = probe.id.get();
        unsafe { KillTimer(std::ptr::null_mut(), stopped) };
        ticks.set(0);
        assert!(run(&|| ticks.get() >= 3 && probe.id.get() != stopped), "both timers run again");
        drop((watch, other));
        let log = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(log.contains("the application's timer was silent"), "{log}");
        assert!(log.contains("Windows no longer had it, and it was started again"), "{log}");
        assert!(log.contains("other code on this thread stopped it"), "{log}");
        assert!(log.contains("calculation: active; 40%"), "{log}");
    }
}
