use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use anyhow::{Result, anyhow};
use objc2_foundation::NSError;

pub const PATIENCE: Duration = Duration::from_secs(15);

pub struct Carry<T>(pub T);

unsafe impl<T> Send for Carry<T> {}

pub fn describe(error: *mut NSError) -> Option<String> {
    let error = unsafe { error.as_ref() }?;
    Some(format!(
        "{} ({} {})",
        error.localizedDescription(),
        error.domain(),
        error.code()
    ))
}

pub fn wait<T>(rx: &Receiver<T>, what: &str) -> Result<T> {
    wait_for(rx, what, PATIENCE)
}

pub fn wait_for<T>(rx: &Receiver<T>, what: &str, patience: Duration) -> Result<T> {
    rx.recv_timeout(patience).map_err(|e| match e {
        RecvTimeoutError::Timeout => anyhow!("{what}: no answer after {} s", patience.as_secs()),
        RecvTimeoutError::Disconnected => anyhow!("{what}: the handler was dropped"),
    })
}
