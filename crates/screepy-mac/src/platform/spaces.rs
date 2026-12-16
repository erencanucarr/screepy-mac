use std::cell::RefCell;
use std::ptr::NonNull;

use anyhow::{Result, anyhow};
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification};
use objc2_foundation::{NSNotification, NSObjectProtocol, NSOperationQueue};

thread_local! {
    static OBSERVER: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> =
        const { RefCell::new(None) };
}

pub fn watch(on_change: fn()) -> Result<()> {
    MainThreadMarker::new().ok_or_else(|| anyhow!("not on the main thread"))?;
    let block = RcBlock::new(move |_: NonNull<NSNotification>| on_change());
    let centre = NSWorkspace::sharedWorkspace().notificationCenter();
    let token = unsafe {
        centre.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceActiveSpaceDidChangeNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    };
    OBSERVER.with_borrow_mut(|slot| {
        if let Some(old) = slot.replace(token) {
            let any: &objc2::runtime::AnyObject = (*old).as_ref();
            unsafe { centre.removeObserver(any) };
        }
    });
    Ok(())
}
