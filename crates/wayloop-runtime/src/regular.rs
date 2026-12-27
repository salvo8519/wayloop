//! Opening a regular file without blocking on what is not one (#416).
//!
//! A path checked with `fs::metadata` and then opened can be replaced in between, and opening a
//! named pipe blocks until a writer comes. So the file is opened first and its type is checked
//! on the open handle, not on the path: what is checked is what is read. On Unix the file is
//! opened with `O_NONBLOCK`, so that opening a pipe does not wait for a writer (it changes
//! nothing for the reads of a regular file), and with `O_NOCTTY`, so that opening a terminal
//! never makes it the controlling terminal of the process. A file of the project is opened with
//! [`FinalLink::Refuse`]: on Unix `O_NOFOLLOW` refuses a path whose last component is a symbolic
//! link, so a link put in place of a file after it was resolved is not followed. Links in the
//! folders above it are still followed, and on other platforms the final link is not refused
//! when the file is opened; the checks made before opening stand alone there. A known limit on
//! Windows: there is no `O_NOFOLLOW`, so a file replaced by a link between the check of its
//! path and its opening is followed; the project file `wayloop.toml` is checked for a link just
//! before it is opened, which narrows that window without closing it.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Whether opening a file follows a symbolic link that is the last component of its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalLink {
    /// The link is followed, as for a file a person names on the command line.
    Follow,
    /// The link is refused on Unix (`O_NOFOLLOW`), as for a file of the project, whose path was
    /// resolved before it is opened.
    Refuse,
}

/// The file at `path`, opened for reading when it is a regular file. A folder, a pipe or a
/// device is refused with [`io::ErrorKind::InvalidInput`] once opened and before any byte is
/// read, so that a read never blocks nor runs without end; with [`FinalLink::Refuse`], a path
/// whose last component is a symbolic link is refused on Unix by the platform when it is opened.
///
/// # Errors
///
/// The error of the platform when `path` cannot be opened (with [`FinalLink::Refuse`], a final
/// symbolic link on Unix) or its metadata cannot be read, and [`io::ErrorKind::InvalidInput`]
/// when it is not a regular file.
pub fn open_regular(path: &Path, link: FinalLink) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut flags = libc::O_NONBLOCK | libc::O_NOCTTY;
        if link == FinalLink::Refuse {
            flags |= libc::O_NOFOLLOW;
        }
        options.custom_flags(flags);
    }
    #[cfg(not(unix))]
    let _ = link;
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

/// Whether `error`, from [`open_regular`], says that the path is not a regular file: a folder,
/// a pipe or a device, or with [`FinalLink::Refuse`] a final symbolic link on Unix (`ELOOP`).
#[must_use]
pub fn not_regular(error: &io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::ELOOP) {
        return true;
    }
    error.kind() == io::ErrorKind::InvalidInput
}

#[cfg(test)]
mod tests {
    use super::{FinalLink, open_regular};
    use std::io::{ErrorKind, Read as _};

    /// A new empty folder for one test.
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wayloop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_regular_file_is_opened_and_read() {
        let dir = folder("regular");
        let path = dir.join("a.txt");
        std::fs::write(&path, b"abc").unwrap();
        for link in [FinalLink::Follow, FinalLink::Refuse] {
            let mut text = String::new();
            open_regular(&path, link)
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            assert_eq!(text, "abc");
        }
        let error = open_regular(&dir, FinalLink::Follow).unwrap_err();
        // On Unix a folder opens for reading, and is refused once its type is read from the
        // handle. Other platforms may refuse to open it at all, with an error of their own:
        // there the test checks only that it is refused.
        #[cfg(unix)]
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        #[cfg(not(unix))]
        let _ = error;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_final_link_is_followed_or_refused_as_asked() {
        let dir = folder("link");
        let target = dir.join("a.txt");
        std::fs::write(&target, b"abc").unwrap();
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(open_regular(&link, FinalLink::Follow).is_ok());
        // `O_NOFOLLOW` refuses the link itself, with the error of the platform: `ELOOP` on
        // Linux and macOS; other systems use other codes (`EMLINK`, `EFTYPE`), so there the
        // test checks only that it is refused.
        let error = open_regular(&link, FinalLink::Refuse).unwrap_err();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        assert_eq!(error.raw_os_error(), Some(libc::ELOOP));
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = error;
        // A link in a folder above the file is still followed.
        let above = dir.join("above");
        std::os::unix::fs::symlink(&dir, &above).unwrap();
        assert!(open_regular(&above.join("a.txt"), FinalLink::Refuse).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_named_pipe_without_a_writer_is_refused_without_blocking() {
        // Opening a pipe for reading blocks until a writer comes, unless `O_NONBLOCK`.
        let dir = folder("fifo");
        let path = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(
            made.as_ref().is_ok_and(std::process::ExitStatus::success),
            "mkfifo did not make the pipe: {made:?}"
        );
        for link in [FinalLink::Follow, FinalLink::Refuse] {
            let error = open_regular(&path, link).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // A device, here `/dev/null`, is refused with the same error, once opened and before
        // any byte is read.
        let error = open_regular(std::path::Path::new("/dev/null"), FinalLink::Follow).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
    }
}
