use anyhow::{Result, anyhow, bail};
use objc2_foundation::NSBundle;
use objc2_service_management::SMAppService;
use screepy_core::service::State;

fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

pub fn state() -> State {
    if !bundled() {
        return State::Unknown;
    }
    State::from_status(unsafe { SMAppService::mainAppService().status() }.0)
}

pub fn set(on: bool) -> Result<()> {
    if !bundled() {
        bail!("Screepy is not running from an app bundle");
    }
    let now = state();
    if (on && now == State::On) || (!on && now == State::Off) {
        return Ok(());
    }
    let service = unsafe { SMAppService::mainAppService() };
    let done = if on {
        unsafe { service.registerAndReturnError() }
    } else {
        unsafe { service.unregisterAndReturnError() }
    };
    done.map_err(|e| anyhow!("{} ({} {})", e.localizedDescription(), e.domain(), e.code()))
}
