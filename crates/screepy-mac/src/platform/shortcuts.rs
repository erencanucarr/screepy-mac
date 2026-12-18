use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFPreferencesAppSynchronize, CFString};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUserDefaults};
use screepy_core::takeover::{DOMAIN, Entry, LIST, ROWS};

fn number(value: Option<Retained<AnyObject>>) -> Option<u64> {
    let number = value?.downcast::<NSNumber>().ok()?;
    u64::try_from(number.longLongValue()).ok()
}

fn entry(list: &NSDictionary<NSString, AnyObject>, id: u32) -> Option<Entry> {
    let item = list.objectForKey(&NSString::from_str(&id.to_string()))?;
    let item = item.downcast::<NSDictionary>().ok()?;
    let field = |name: &str| item.objectForKey(&NSString::from_str(name));
    let enabled = field("enabled")
        .and_then(|v| v.downcast::<NSNumber>().ok())
        .is_none_or(|n| n.boolValue());
    let parameters = field("value")
        .and_then(|v| v.downcast::<NSDictionary>().ok())
        .and_then(|v| v.objectForKey(&NSString::from_str("parameters")))
        .and_then(|v| v.downcast::<NSArray>().ok());
    let parameter = |i: usize| {
        parameters
            .as_ref()
            .filter(|p| p.count() > i)
            .and_then(|p| number(Some(p.objectAtIndex(i))))
    };
    Some(Entry {
        enabled,
        code: parameter(1),
        modifiers: parameter(2),
    })
}

pub fn screenshot_shortcuts() -> Vec<(u32, Entry)> {
    CFPreferencesAppSynchronize(&CFString::from_str(DOMAIN));
    let Some(defaults) = NSUserDefaults::initWithSuiteName(
        NSUserDefaults::alloc(),
        Some(&NSString::from_str(DOMAIN)),
    ) else {
        return Vec::new();
    };
    let Some(list) = defaults.dictionaryForKey(&NSString::from_str(LIST)) else {
        return Vec::new();
    };
    ROWS.iter()
        .filter_map(|row| entry(&list, row.id).map(|e| (row.id, e)))
        .collect()
}
