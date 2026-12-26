//! The threads that a [`crate::Background`] runs its jobs on: no more than a few at a time, however many are asked for.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

/// More requests than this at once gain nothing, and a workbook can ask for thousands.
const MOST_THREADS: usize = 16;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone, Default)]
pub(crate) struct Jobs(Arc<Mutex<(VecDeque<Job>, usize)>>);

impl Jobs {
    fn held(&self) -> MutexGuard<'_, (VecDeque<Job>, usize)> {
        self.0.lock().unwrap_or_else(|held| held.into_inner())
    }

    pub(crate) fn add(&self, job: impl FnOnce() + Send + 'static) {
        self.held().0.push_back(Box::new(job));
        self.start();
    }

    /// Starts a thread where a job waits for one. The computer can refuse it; the job then waits for the next call.
    pub(crate) fn start(&self) {
        let mut held = self.held();
        if held.0.is_empty() || held.1 >= MOST_THREADS {
            return;
        }
        let jobs = self.clone();
        let started = std::thread::Builder::new().spawn(move || {
            let _running = Running(jobs.clone());
            loop {
                // The lock is not held while the job runs.
                let next = jobs.held().0.pop_front();
                let Some(job) = next else { return };
                job();
            }
        });
        held.1 += usize::from(started.is_ok());
    }
}

/// A thread that runs jobs, also when one of them panics.
struct Running(Jobs);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.held().1 -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::{AtomicUsize, Ordering::SeqCst}, mpsc};

    /// Native-only: threads.
    #[test]
    fn a_thousand_jobs_share_a_few_threads_and_one_that_panics_stops_none() {
        let (jobs, now, most) = (Jobs::default(), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (done, heard) = mpsc::channel();
        jobs.add(|| panic!("a job that panics"));
        for n in 0..1_000 {
            let (now, most, done) = (now.clone(), most.clone(), done.clone());
            jobs.add(move || {
                most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                std::thread::yield_now();
                now.fetch_sub(1, SeqCst);
                let _ = done.send(n);
            });
        }
        let mut heard: Vec<i32> = heard.iter().take(1_000).collect();
        heard.sort_unstable();
        assert_eq!(heard, (0..1_000).collect::<Vec<_>>());
        assert!(most.load(SeqCst) <= MOST_THREADS);
    }
}
