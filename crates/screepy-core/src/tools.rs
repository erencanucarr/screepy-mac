use std::fmt;
use std::io;

#[derive(Debug)]
pub struct Missing(pub &'static str);

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is not installed", self.0)
    }
}

impl std::error::Error for Missing {}

pub fn spawn_error(tool: &'static str, err: io::Error) -> anyhow::Error {
    if err.kind() == io::ErrorKind::NotFound {
        Missing(tool).into()
    } else {
        anyhow::Error::new(err).context(format!("cannot run {tool}"))
    }
}

pub fn missing(err: &anyhow::Error) -> Option<&'static str> {
    err.chain()
        .find_map(|e| e.downcast_ref::<Missing>())
        .map(|m| m.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn not_found_names_the_tool() {
        let e = spawn_error("tesseract", io::Error::from(io::ErrorKind::NotFound));
        assert_eq!(missing(&e), Some("tesseract"));
        assert_eq!(e.to_string(), "tesseract is not installed");
    }

    #[test]
    fn found_through_context() {
        let e: anyhow::Result<()> = Err(spawn_error(
            "zbarimg",
            io::Error::from(io::ErrorKind::NotFound),
        ));
        let e = e.context("scan failed").unwrap_err();
        assert_eq!(missing(&e), Some("zbarimg"));
    }

    #[test]
    fn other_errors_are_not_missing() {
        let e = spawn_error("ffmpeg", io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(missing(&e), None);
        assert!(e.to_string().contains("cannot run ffmpeg"));
    }
}
