use crate::error::{AppError, CommandError};
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::thread::{self, ThreadId};
use tauri::ipc::Channel;

struct ActiveOperation {
    progress: Option<Channel<Option<u32>>>,
    worker: Option<ThreadId>,
    transfer: Option<(u32, Arc<AtomicBool>)>,
}

static ACTIVE: Mutex<Option<ActiveOperation>> = Mutex::new(None);
static NEXT_TRANSFER_ID: AtomicU32 = AtomicU32::new(1);

fn active_operation() -> MutexGuard<'static, Option<ActiveOperation>> {
    ACTIVE.lock().unwrap_or_else(|error| error.into_inner())
}

struct OperationGuard;

impl OperationGuard {
    fn begin(progress: Option<Channel<Option<u32>>>) -> Result<Self, AppError> {
        let mut active = active_operation();
        if active.is_some() {
            return Err(AppError::OperationBusy);
        }
        *active = Some(ActiveOperation {
            progress,
            worker: None,
            transfer: None,
        });
        Ok(Self)
    }

    fn assign_worker(&self) {
        if let Some(operation) = active_operation().as_mut() {
            operation.worker = Some(thread::current().id());
        }
    }
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        *active_operation() = None;
    }
}

pub async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    run_with_progress(None, work).await
}

pub async fn run_with_progress<T: Send + 'static>(
    progress: Option<Channel<Option<u32>>>,
    work: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    let guard = OperationGuard::begin(progress)?;
    tauri::async_runtime::spawn_blocking(move || {
        guard.assign_worker();
        let _guard = guard;
        work()
    })
    .await
    .map_err(|_| AppError::OperationFailed)?
}

pub struct GitTransfer {
    pub cancelled: Arc<AtomicBool>,
    progress: Option<Channel<Option<u32>>>,
}

impl GitTransfer {
    pub fn begin() -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = active_operation().as_mut().and_then(|operation| {
            if operation.worker != Some(thread::current().id()) {
                return None;
            }
            let progress = operation.progress.clone()?;
            let id = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
            operation.transfer = Some((id, Arc::clone(&cancelled)));
            Some((progress, id))
        });
        let progress = progress.map(|(channel, id)| {
            let _ = channel.send(Some(id));
            channel
        });
        Self {
            cancelled,
            progress,
        }
    }
}

impl Drop for GitTransfer {
    fn drop(&mut self) {
        if let Some(progress) = &self.progress {
            if let Some(operation) = active_operation().as_mut() {
                operation.transfer = None;
            }
            let _ = progress.send(None);
        }
    }
}

#[tauri::command]
pub fn cancel_operation(transfer_id: u32) {
    if let Some((id, cancelled)) = active_operation()
        .as_ref()
        .and_then(|operation| operation.transfer.as_ref())
        && *id == transfer_id
    {
        cancelled.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_only_affects_the_matching_live_transfer() {
        let progress = Channel::new(|_| Ok(()));
        let guard = OperationGuard::begin(Some(progress)).unwrap();
        guard.assign_worker();
        assert!(matches!(
            OperationGuard::begin(None),
            Err(AppError::OperationBusy)
        ));

        let transfer = GitTransfer::begin();
        let id = active_operation()
            .as_ref()
            .unwrap()
            .transfer
            .as_ref()
            .unwrap()
            .0;
        cancel_operation(id.wrapping_add(1));
        assert!(!transfer.cancelled.load(Ordering::SeqCst));
        cancel_operation(id);
        assert!(transfer.cancelled.load(Ordering::SeqCst));
        drop(transfer);
        assert!(active_operation().as_ref().unwrap().transfer.is_none());

        let next = GitTransfer::begin();
        cancel_operation(id);
        assert!(!next.cancelled.load(Ordering::SeqCst));
        drop(next);
        drop(guard);
        assert!(OperationGuard::begin(None).is_ok());
    }
}
