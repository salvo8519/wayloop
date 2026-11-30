//! Opening a regular file without blocking on what is not one (#416).
//!
//! A path checked with `fs::metadata` and then opened can be replaced in between, and opening a
//! named pipe blocks until a writer comes. So the file is opened first, without blocking on Unix
//! (`O_NONBLOCK`, which changes nothing for the reads of a regular file), and the metadata is
//! read from the open handle: what is checked is what is read.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// The file at `path`, opened for reading when it is a regular file. A folder, a pipe or a
/// device is refused with [`io::ErrorKind::InvalidInput`] once opened and before any byte is
/// read, so that a read never blocks nor runs without end.
///
/// # Errors
///
/// The error of the platform when `path` cannot be opened or its metadata cannot be read, and
/// [`io::ErrorKind::InvalidInput`] when it is not a regular file.
pub fn open_regular(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::open_regular;
    use std::io::{ErrorKind, Read as _};

    #[test]
    fn a_regular_file_is_opened_and_read() {
        let dir = std::env::temp_dir().join(format!("wayloop-regular-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, b"abc").unwrap();
        let mut text = String::new();
        open_regular(&path)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "abc");
        // A folder is refused once opened.
        let error = open_regular(&dir).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_named_pipe_without_a_writer_is_refused_without_blocking() {
        // Opening a pipe for reading blocks until a writer comes, unless `O_NONBLOCK`.
        let dir = std::env::temp_dir().join(format!("wayloop-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pipe");
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .is_ok_and(|s| s.success());
        if made {
            let error = open_regular(&path).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // A device is refused too.
        let error = open_regular(std::path::Path::new("/dev/null")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }
}
