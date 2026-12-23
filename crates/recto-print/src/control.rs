use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub number: usize,
    pub count: usize,
}

#[derive(Clone)]
pub struct Control {
    cancelled: Arc<AtomicBool>,
    on_progress: Arc<dyn Fn(Progress) + Send + Sync>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("printing was cancelled")]
pub(crate) struct Cancelled;

impl Control {
    pub fn new(on_progress: impl Fn(Progress) + Send + Sync + 'static) -> Self {
        Self {
            cancelled: Arc::default(),
            on_progress: Arc::new(on_progress),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    #[cfg(any(
        test,
        all(any(windows, target_os = "macos"), feature = "system-dialogs")
    ))]
    pub(crate) fn silent(&self) -> Self {
        Self {
            cancelled: self.cancelled.clone(),
            on_progress: Arc::new(|_| {}),
        }
    }

    pub(crate) fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }

    pub(crate) fn report(&self, progress: Progress) {
        (self.on_progress)(progress);
    }
}

impl Default for Control {
    fn default() -> Self {
        Self::new(|_| {})
    }
}

impl fmt::Debug for Control {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Control")
            .field("cancelled", &self.is_cancelled())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_copy_is_cancelled_with_its_origin() {
        let control = Control::new(|_| panic!("nobody asked for progress"));
        let silent = control.silent();
        silent.report(Progress {
            number: 1,
            count: 1,
        });
        assert!(silent.check().is_ok());
        control.cancel();
        assert!(silent.check().is_err());
    }
}
