use std::cell::RefCell;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSPasteboardWriting, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};

const ICON: f64 = 64.0;

static ON_END: OnceLock<fn(bool)> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ScreepyDragSource"]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn mask(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _at: NSPoint, operation: NSDragOperation) {
            if let Some(on_end) = ON_END.get() {
                on_end(operation != NSDragOperation::None);
            }
        }
    }
);

impl Source {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

pub fn begin(number: isize, file: &Path, on_end: fn(bool)) -> Result<()> {
    let mtm = MainThreadMarker::new().context("not on the main thread")?;
    let _ = ON_END.set(on_end);
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .windowWithWindowNumber(number)
        .context("the card window is gone")?;
    let view = window.contentView().context("the card has no view")?;
    let event = app.currentEvent().context("no mouse event to drag from")?;
    let path = NSString::from_str(&file.to_string_lossy());
    let url = NSURL::fileURLWithPath(&path);
    let writer: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*url);
    let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
    let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
    let at = view.convertPoint_fromView(event.locationInWindow(), None);
    let frame = NSRect::new(
        NSPoint::new(at.x - ICON / 2.0, at.y - ICON / 2.0),
        NSSize::new(ICON, ICON),
    );
    let contents: &AnyObject = &icon;
    unsafe { item.setDraggingFrame_contents(frame, Some(contents)) };
    let source =
        SOURCE.with_borrow_mut(|kept| kept.get_or_insert_with(|| Source::new(mtm)).clone());
    view.beginDraggingSessionWithItems_event_source(
        &NSArray::from_retained_slice(&[item]),
        &event,
        ProtocolObject::from_ref(&*source),
    );
    Ok(())
}
