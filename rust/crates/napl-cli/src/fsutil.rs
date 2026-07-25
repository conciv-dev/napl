//! Filesystem writes and mode changes: the whole surface (`write`, `set_mode`,
//! `read_opt`, `READONLY_MODE`, `WRITABLE_MODE`) is the NAPL-generated `fsutil_io`
//! crate, composed by the generated command crates. The unit corpus below rides
//! along as the regression net.

#[cfg(test)]
mod tests {
    use fsutil_io::{read_opt, set_mode, write, READONLY_MODE, WRITABLE_MODE};

    #[test]
    fn read_opt_returns_none_for_missing() {
        let missing = std::env::temp_dir().join(format!("napl-missing-{}", std::process::id()));
        assert!(read_opt(&missing).unwrap().is_none());
    }

    #[test]
    fn write_then_set_mode_round_trips() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("napl-mode-{}.txt", std::process::id()));
        write(&path, "hello").unwrap();
        assert_eq!(read_opt(&path).unwrap().as_deref(), Some("hello"));
        set_mode(&path, READONLY_MODE).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, READONLY_MODE);
        set_mode(&path, WRITABLE_MODE).unwrap();
        std::fs::remove_file(&path).ok();
    }
}
