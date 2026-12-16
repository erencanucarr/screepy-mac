use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};

use super::host::MicAccess;
use super::reply::wait_for;

const ANSWER_PATIENCE: Duration = Duration::from_secs(120);

pub fn access() -> MicAccess {
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return MicAccess::Denied;
    };
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
    if status == AVAuthorizationStatus::Authorized {
        MicAccess::Granted
    } else if status == AVAuthorizationStatus::NotDetermined {
        MicAccess::Undecided
    } else {
        MicAccess::Denied
    }
}

/// Shows the system prompt and waits until the user answers it.
pub fn request() -> bool {
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return false;
    };
    let (tx, rx) = mpsc::channel();
    let answered = RcBlock::new(move |granted: Bool| {
        let _ = tx.send(granted.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered) };
    match wait_for(&rx, "microphone permission", ANSWER_PATIENCE) {
        Ok(granted) => granted,
        Err(e) => {
            screepy_core::log_warn!("{e:#}");
            false
        }
    }
}
