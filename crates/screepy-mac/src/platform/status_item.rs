use std::cell::RefCell;
use std::sync::OnceLock;

use anyhow::{Result, anyhow};
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBitmapImageRep, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSImage, NSMenu,
    NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSData, NSObject, NSObjectProtocol, NSSize, NSString};
use screepy_core::keys::Shortcut;

use super::host::MenuEntry;

const SYMBOL: &str = "camera.viewfinder";
const ICON_POINTS: f64 = 18.0;
const ICON: [&[u8]; 2] = [
    include_bytes!("../../../../assets/logo/MenuBarTemplate.png"),
    include_bytes!("../../../../assets/logo/MenuBarTemplate@2x.png"),
];
const FALLBACK_TITLE: &str = "S";

static ON_PICK: OnceLock<fn(u32)> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ScreepyMenuTarget"]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            if let (Some(on_pick), Ok(id)) = (ON_PICK.get(), u32::try_from(sender.tag())) {
                on_pick(id);
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

struct Installed {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
}

thread_local! {
    static INSTALLED: RefCell<Option<Installed>> = const { RefCell::new(None) };
}

fn own_icon(tip: &str) -> Option<Retained<NSImage>> {
    let size = NSSize::new(ICON_POINTS, ICON_POINTS);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    for png in ICON {
        let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(png))?;
        rep.setSize(size);
        image.addRepresentation(&rep);
    }
    image.setAccessibilityDescription(Some(&NSString::from_str(tip)));
    Some(image)
}

fn icon(tip: &str) -> Option<Retained<NSImage>> {
    own_icon(tip).or_else(|| {
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(SYMBOL),
            Some(&NSString::from_str(tip)),
        )
    })
}

fn key_equivalent(shortcut: &Shortcut) -> Option<(String, NSEventModifierFlags)> {
    let mut chars = shortcut.key.chars();
    let (Some(_), None) = (chars.next(), chars.next()) else {
        return None;
    };
    let mut mask = NSEventModifierFlags::empty();
    for (on, flag) in [
        (shortcut.control, NSEventModifierFlags::Control),
        (shortcut.option, NSEventModifierFlags::Option),
        (shortcut.shift, NSEventModifierFlags::Shift),
        (shortcut.command, NSEventModifierFlags::Command),
    ] {
        if on {
            mask |= flag;
        }
    }
    Some((shortcut.key.clone(), mask))
}

fn menu(entries: &[MenuEntry], target: &Target, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for entry in entries {
        if entry.id == MenuEntry::SEPARATOR {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            continue;
        }
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(&entry.title),
                Some(sel!(pick:)),
                &NSString::new(),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        item.setTag(entry.id as isize);
        if entry.checked {
            item.setState(NSControlStateValueOn);
        }
        item.setEnabled(entry.enabled);
        if let Some((key, mask)) = entry.key.as_ref().and_then(key_equivalent) {
            item.setKeyEquivalent(&NSString::from_str(&key));
            item.setKeyEquivalentModifierMask(mask);
        }
        menu.addItem(&item);
    }
    menu
}

pub fn show(entries: &[MenuEntry], tip: &str, on_pick: fn(u32)) -> Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow!("the menu bar item needs the main thread"))?;
    let _ = ON_PICK.set(on_pick);
    INSTALLED.with_borrow_mut(|slot| {
        let installed = slot.get_or_insert_with(|| {
            let item =
                NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            Installed {
                item,
                target: Target::new(mtm),
            }
        });
        if let Some(button) = installed.item.button(mtm) {
            match icon(tip) {
                Some(image) => {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                }
                None => button.setTitle(&NSString::from_str(FALLBACK_TITLE)),
            }
            button.setToolTip(Some(&NSString::from_str(tip)));
        }
        let menu = menu(entries, &installed.target, mtm);
        installed.item.setMenu(Some(&menu));
    });
    Ok(())
}

pub fn popup(entries: &[MenuEntry]) -> Result<()> {
    let mtm = MainThreadMarker::new().ok_or_else(|| anyhow!("menus need the main thread"))?;
    let target = INSTALLED
        .with_borrow(|slot| slot.as_ref().map(|installed| installed.target.clone()))
        .ok_or_else(|| anyhow!("the menu bar item is not installed"))?;
    let menu = menu(entries, &target, mtm);
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    Ok(())
}
