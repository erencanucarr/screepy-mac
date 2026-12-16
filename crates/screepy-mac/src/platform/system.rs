use std::ffi::CString;
use std::ptr::null_mut;

use objc2_foundation::NSProcessInfo;

fn sysctl(name: &str) -> Option<String> {
    let name = CString::new(name).ok()?;
    let mut len = 0usize;
    let asked =
        unsafe { libc::sysctlbyname(name.as_ptr(), null_mut(), &raw mut len, null_mut(), 0) };
    if asked != 0 || len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let read = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            &raw mut len,
            null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    buf.truncate(len);
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf).ok().filter(|s| !s.is_empty())
}

pub fn os_version() -> String {
    let v = NSProcessInfo::processInfo().operatingSystemVersion();
    let number = format!("{}.{}.{}", v.majorVersion, v.minorVersion, v.patchVersion);
    match sysctl("kern.osversion") {
        Some(build) => format!("{number} ({build})"),
        None => number,
    }
}

pub fn hardware() -> String {
    [
        sysctl("hw.model"),
        sysctl("machdep.cpu.brand_string"),
        sysctl("hw.machine").or_else(|| Some(std::env::consts::ARCH.to_owned())),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}
