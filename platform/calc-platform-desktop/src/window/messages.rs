//! The thread's message loop: the system's events, and beside them the messages for the thread itself (a timer's tick, a
//! finished [`Background`] job), which only [`run_message_loop`] hands out. A loop inside a dialog or inside
//! [`pump_window_messages`] leaves those waiting, as Windows' own does.
use crate::jobs::Jobs;
use super::system;
use std::{
    cell::Cell,
    collections::VecDeque,
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};

/// A message for the thread itself, not for a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadMessage {
    /// A [`TimerWatch`] ticked; the number is the id it was started with.
    Timer(usize),
    /// A [`Background`] job finished.
    Background,
}

type Queue = Arc<Mutex<VecDeque<ThreadMessage>>>;

thread_local! {
    static QUEUE: Queue = Queue::default();
    /// Whether Escape was pressed in a window since [`pump_window_messages`] last asked.
    static ESCAPED: Cell<bool> = const { Cell::new(false) };
}

/// Add `message` to a thread's queue, unless the same one waits there already.
fn post(queue: &Queue, message: ThreadMessage) {
    let mut queue = queue.lock().unwrap_or_else(|held| held.into_inner());
    if !queue.contains(&message) {
        queue.push_back(message);
    }
}

pub(super) fn escape_pressed() {
    ESCAPED.set(true);
}

/// Dispatches every window event waiting for this thread, while code below the message loop is paused. Whether Escape
/// was pressed in one of the windows meanwhile.
pub fn pump_window_messages() -> bool {
    ESCAPED.set(false);
    while system::turn(false) {}
    ESCAPED.get()
}

/// Runs the calling thread's message loop until `stop` says so (checked before each wait). A message for the thread
/// itself goes to `on_thread_message`.
pub fn run_message_loop(mut stop: impl FnMut() -> bool, mut on_thread_message: impl FnMut(ThreadMessage)) {
    let queue = QUEUE.with(Arc::clone);
    while !stop() {
        let next = queue.lock().unwrap_or_else(|held| held.into_inner()).pop_front();
        match next {
            Some(message) => {
                on_thread_message(message);
                // The window's events do not wait for a queue that a busy calculation keeps filled.
                system::turn(false);
            }
            None => {
                system::turn(true);
            }
        }
    }
}

/// The timer an application's work runs on. Windows' own watches that no add-in stops it; nothing can stop this one.
pub struct TimerWatch {
    _timer: system::Timer,
}

impl TimerWatch {
    pub fn start(id: usize, milliseconds: u32) -> Result<Self, String> {
        let queue = QUEUE.with(Arc::clone);
        let timer = system::Timer::start(Duration::from_millis(milliseconds.into()), move || post(&queue, ThreadMessage::Timer(id)));
        Ok(Self { _timer: timer })
    }

    /// One tick of the application, whose work `tick` does.
    pub fn tick(&self, tick: impl FnOnce()) {
        tick();
    }

    /// Windows keeps a log of its timer and of the calculation, to look into a timer that was lost there.
    pub fn note_calculation(&self, _state: impl FnOnce() -> String) {}

    pub fn check(&self) {}
}

/// Jobs that run off the calling thread, and the results of those that have finished.
pub struct Background<T> {
    asked: Queue,
    jobs: Jobs,
    done: Arc<Mutex<Vec<T>>>,
}

impl<T> fmt::Debug for Background<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Background").finish_non_exhaustive()
    }
}

impl<T: Send + 'static> Background<T> {
    /// Jobs whose finish is announced to the calling thread.
    pub fn new() -> Self {
        Self { asked: QUEUE.with(Arc::clone), jobs: Jobs::default(), done: Arc::default() }
    }

    /// Runs `work` on another thread and queues its result, then tells the thread that made this.
    pub fn spawn(&self, work: impl FnOnce() -> T + Send + 'static) {
        let (done, asked) = (self.done.clone(), self.asked.clone());
        self.jobs.add(move || {
            let result = work();
            done.lock().unwrap_or_else(|held| held.into_inner()).push(result);
            post(&asked, ThreadMessage::Background);
            system::wake();
        });
    }

    /// The finished results, oldest first.
    pub fn take(&self) -> Vec<T> {
        self.jobs.start();
        std::mem::take(&mut *self.done.lock().unwrap_or_else(|held| held.into_inner()))
    }
}

impl<T: Send + 'static> Default for Background<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, time::Instant};

    /// Native-only: GLib's timer and a job on a thread of its own. Both reach the loop, and a pump inside a tick
    /// leaves them for it. A Mac's events belong to the first thread, which no test here has: `tests/mac_loop.rs`.
    #[cfg_attr(target_os = "macos", ignore = "tests/mac_loop.rs has it on the first thread")]
    #[test]
    fn the_loop_hands_out_ticks_and_finished_jobs() {
        const ID: usize = 7;
        let timer = TimerWatch::start(ID, 1).unwrap();
        let jobs = Background::<u32>::new();
        jobs.spawn(|| 5);
        let (ticks, done, started) = (Cell::new(0), RefCell::new(Vec::new()), Instant::now());
        run_message_loop(
            || ticks.get() >= 3 && !done.borrow().is_empty() || started.elapsed() > Duration::from_secs(10),
            |message| match message {
                ThreadMessage::Timer(id) => {
                    assert_eq!(id, ID);
                    let before = ticks.get();
                    pump_window_messages();
                    assert_eq!(ticks.get(), before);
                    ticks.set(before + 1);
                }
                ThreadMessage::Background => done.borrow_mut().extend(jobs.take()),
            },
        );
        drop(timer);
        assert!(ticks.get() >= 3, "{} ticks", ticks.get());
        assert_eq!(*done.borrow(), [5]);
    }
}
