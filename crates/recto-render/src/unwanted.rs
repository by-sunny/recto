use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub(crate) struct Unwanted {
    jobs: Mutex<HashSet<u64>>,
    count: AtomicUsize,
}

impl Unwanted {
    pub fn add(&self, job: u64) {
        let mut jobs = self.jobs();
        jobs.insert(job);
        self.count.store(jobs.len(), Ordering::Release);
    }

    pub fn forget(&self, job: u64) {
        if self.count.load(Ordering::Acquire) > 0 {
            let mut jobs = self.jobs();
            jobs.remove(&job);
            self.count.store(jobs.len(), Ordering::Release);
        }
    }

    pub fn contains(&self, job: u64) -> bool {
        self.count.load(Ordering::Acquire) > 0 && self.jobs().contains(&job)
    }

    fn jobs(&self) -> MutexGuard<'_, HashSet<u64>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
