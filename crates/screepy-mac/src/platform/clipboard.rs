use anyhow::{Result, bail};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypePNG,
    NSPasteboardTypeString, NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSString, NSURL};
use screepy_core::clipboard::{CONCEALED, Clip, Entry, Snapshot};

pub fn count() -> i64 {
    NSPasteboard::generalPasteboard().changeCount() as i64
}

pub fn read() -> Snapshot {
    let board = NSPasteboard::generalPasteboard();
    let mut items = Vec::new();
    for item in board.pasteboardItems().unwrap_or_default().iter() {
        let mut entry = Entry::new();
        for kind in item.types().iter() {
            let data = item.dataForType(&kind).map(|d| d.to_vec());
            entry.push((kind.to_string(), data.unwrap_or_default()));
        }
        items.push(entry);
    }
    Snapshot { items }
}

pub fn clear() -> i64 {
    NSPasteboard::generalPasteboard().clearContents() as i64
}

pub fn write(clip: &Clip) -> Result<i64> {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let done = match clip {
        Clip::Png(bytes) => board.setData_forType(Some(&NSData::with_bytes(bytes)), unsafe {
            NSPasteboardTypePNG
        }),
        Clip::Text { text, secret } => {
            let done = board
                .setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
            if *secret {
                board.setData_forType(Some(&NSData::new()), &NSString::from_str(CONCEALED));
            }
            done
        }
        Clip::File(path) => {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            match url.absoluteString() {
                Some(text) => board.setString_forType(&text, unsafe { NSPasteboardTypeFileURL }),
                None => false,
            }
        }
    };
    if !done {
        bail!("the clipboard refused the data");
    }
    Ok(count())
}

pub fn put(snapshot: &Snapshot) -> Result<i64> {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let mut objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
    for entry in &snapshot.items {
        let item = NSPasteboardItem::new();
        for (kind, data) in entry {
            item.setData_forType(&NSData::with_bytes(data), &NSString::from_str(kind));
        }
        objects.push(ProtocolObject::from_retained(item));
    }
    if !objects.is_empty() && !board.writeObjects(&NSArray::from_retained_slice(&objects)) {
        bail!("the clipboard refused the earlier content");
    }
    Ok(count())
}
