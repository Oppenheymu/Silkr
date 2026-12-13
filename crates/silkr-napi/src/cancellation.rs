use core::sync::atomic::{AtomicBool, Ordering};
use napi_derive::napi;
use silkr_core::Error;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// Single-use handle. Only the worker task owns the snapshot.
#[napi]
#[derive(Default)]
pub struct Cancellation {
    task: OnceLock<Weak<TaskState>>,
}

#[napi]
impl Cancellation {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    #[napi]
    pub fn cancel(&self) {
        // Cancelling before submission permanently closes this handle.
        if let Some(task) = self.task.get_or_init(Weak::new).upgrade() {
            task.cancelled.store(true, Ordering::Release);
            // The worker holds the lock only while taking ownership, never
            // during codec work. Release a queued snapshot immediately.
            drop(task.take_input());
        }
    }
}

pub(super) struct TaskState {
    cancelled: AtomicBool,
    pending: Mutex<Option<Vec<u8>>>,
}

impl TaskState {
    pub(super) fn snapshot(input: &[u8], token: Option<&Cancellation>) -> Result<Arc<Self>, Error> {
        if token.is_some_and(|token| token.task.get().is_some()) {
            return Err(Error::Aborted);
        }
        // JavaScript can mutate or detach its input after this call returns.
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(input.len())
            .map_err(|_| Error::AllocationFailed)?;
        bytes.extend_from_slice(input);
        let state = Arc::new(Self {
            cancelled: AtomicBool::new(false),
            pending: Mutex::new(Some(bytes)),
        });
        if let Some(token) = token {
            token
                .task
                .set(Arc::downgrade(&state))
                .map_err(|_| Error::Aborted)?;
        }
        Ok(state)
    }

    pub(super) fn take_input(&self) -> Result<Vec<u8>, Error> {
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            .ok_or(Error::Aborted)
    }

    pub(super) fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}
