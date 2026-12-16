use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNNotificationSettings, UNUserNotificationCenter,
};
use screepy_core::notify::{Alerts, alerts};

use super::reply::wait_for;

pub const DENIED: &str = "notifications are not allowed for Screepy; turn them on in System \
Settings > Notifications > Screepy to see when a capture was saved or failed";

pub const UNBUNDLED: &str = "unavailable (not running from an app bundle)";

const SETTINGS_PATIENCE: Duration = Duration::from_secs(3);

fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

fn read(settings: NonNull<UNNotificationSettings>) -> Alerts {
    let settings = unsafe { settings.as_ref() };
    alerts(
        settings.authorizationStatus().0,
        settings.alertSetting().0,
        settings.alertStyle().0,
        settings.notificationCenterSetting().0,
    )
}

pub fn state() -> String {
    if !bundled() {
        return UNBUNDLED.to_owned();
    }
    let (tx, rx) = mpsc::channel();
    let answer = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let _ = tx.send(read(settings).text);
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .getNotificationSettingsWithCompletionHandler(&answer);
    wait_for(&rx, "notification settings", SETTINGS_PATIENCE)
        .unwrap_or_else(|e| format!("unknown ({e:#})"))
}

fn log_state() {
    let answer = RcBlock::new(|settings: NonNull<UNNotificationSettings>| {
        let found = read(settings);
        if found.shown {
            screepy_core::log_info!("notifications: {}", found.text);
        } else {
            screepy_core::log_warn!("notifications: {}; {DENIED}", found.text);
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .getNotificationSettingsWithCompletionHandler(&answer);
}

pub fn request_authorization() {
    if !bundled() {
        screepy_core::log_info!("notifications are off: not running from an app bundle");
        return;
    }
    let done = RcBlock::new(|granted: Bool, error: *mut NSError| {
        if let Some(error) = unsafe { error.as_ref() } {
            screepy_core::log_warn!(
                "{DENIED} ({} {} {})",
                error.localizedDescription(),
                error.domain(),
                error.code()
            );
        } else if granted.as_bool() {
            log_state();
        } else {
            screepy_core::log_warn!("{DENIED}");
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
}
