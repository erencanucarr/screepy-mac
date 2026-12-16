use std::path::Path;

const SCRATCH: [(&str, &str); 6] = [
    ("screepy-pin-", ".png"),
    ("screepy-text-", ".png"),
    ("screepy-scan-", ".png"),
    ("screepy-ocrwork-", ".png"),
    ("screepy-rec-thumb-", ".png"),
    ("screepy-rec-", ".mp4"),
];

pub fn is_scratch(name: &str) -> bool {
    SCRATCH.iter().any(|(prefix, ext)| {
        name.len() > prefix.len() + ext.len() && name.starts_with(prefix) && name.ends_with(ext)
    })
}

pub fn sweep(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        if !is_scratch(&e.file_name().to_string_lossy()) {
            continue;
        }
        let path = e.path();
        let regular = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file());
        if regular && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_screepy_scratch_files_are_swept() {
        let dir = std::env::temp_dir().join(format!("screepy-scratch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "screepy-pin-1.png",
            "screepy-rec-9.mp4",
            "screepy-clip-1.png",
            "screepy.sock.lock",
            "screepy-pin-.png",
            "notes.txt",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.join("screepy-text-dir.png")).unwrap();
        assert!(is_scratch("screepy-rec-thumb-3.png"));
        assert!(!is_scratch("screepy-pin-.png"));
        assert_eq!(sweep(&dir), 2);
        assert!(dir.join("screepy-clip-1.png").exists());
        assert!(dir.join("screepy.sock.lock").exists());
        assert!(dir.join("screepy-text-dir.png").is_dir());
        assert_eq!(sweep(&dir.join("missing")), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
