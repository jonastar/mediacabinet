//! File errors an admin can act on: which file or folder, and what the server
//! couldn't do there. The system's own error goes along for the log.

use std::io;
use std::path::Path;

/// The text is shown to admins, and to tools that import (`POST /imports`).
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct FileError {
    message: String,
    source: io::Error,
}

impl FileError {
    pub fn new(message: impl Into<String>, source: io::Error) -> Self {
        FileError {
            message: message.into(),
            source,
        }
    }

    /// `file` couldn't be read.
    pub fn read(file: &Path, source: io::Error) -> Self {
        let file = file.display();
        let message = match source.kind() {
            io::ErrorKind::PermissionDenied => {
                format!("The server isn't allowed to read {file}.")
            }
            io::ErrorKind::NotFound => format!("{file} isn't there."),
            _ => format!("The server couldn't read {file}: {source}."),
        };
        FileError::new(message, source)
    }

    /// `to`, or a folder on the way to it, couldn't be made. Names the folder
    /// that's there, as that's the one to fix.
    pub fn write(to: &Path, source: io::Error) -> Self {
        if source.kind() == io::ErrorKind::AlreadyExists {
            return FileError::new(format!("{} already exists.", to.display()), source);
        }
        let folder = to.ancestors().skip(1).find(|p| p.is_dir());
        FileError::in_folder("write to", folder.unwrap_or(to), source)
    }

    /// `file` couldn't be deleted, or moved away.
    pub fn remove(file: &Path, source: io::Error) -> Self {
        FileError::in_folder("remove files from", file.parent().unwrap_or(file), source)
    }

    fn in_folder(action: &str, folder: &Path, source: io::Error) -> Self {
        let folder = folder.display();
        let message = match source.kind() {
            io::ErrorKind::PermissionDenied => {
                format!("The server isn't allowed to {action} {folder}.")
            }
            io::ErrorKind::StorageFull => format!("The disk is full: no space left in {folder}."),
            io::ErrorKind::QuotaExceeded => format!("The disk quota is used up in {folder}."),
            io::ErrorKind::ReadOnlyFilesystem => {
                format!("The server can't {action} {folder}, as it's on a read-only file system.")
            }
            _ => format!("The server couldn't {action} {folder}: {source}."),
        };
        FileError::new(message, source)
    }

    pub fn kind(&self) -> io::ErrorKind {
        self.source.kind()
    }

    /// The system's error, for the log.
    pub fn cause(&self) -> &io::Error {
        &self.source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_to_fix_and_where() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display();
        // The movie's folder isn't there yet, so the library's is named.
        let to = dir.path().join("Film (2020)/Film (2020).mkv");
        let write = |kind: io::ErrorKind| FileError::write(&to, kind.into()).to_string();
        assert_eq!(
            write(io::ErrorKind::PermissionDenied),
            format!("The server isn't allowed to write to {root}.")
        );
        assert_eq!(
            write(io::ErrorKind::StorageFull),
            format!("The disk is full: no space left in {root}.")
        );
        assert_eq!(
            write(io::ErrorKind::ReadOnlyFilesystem),
            format!("The server can't write to {root}, as it's on a read-only file system.")
        );
        let from = Path::new("/downloads/film.mkv");
        let denied = || io::ErrorKind::PermissionDenied.into();
        assert_eq!(
            FileError::read(from, denied()).to_string(),
            "The server isn't allowed to read /downloads/film.mkv."
        );
        assert_eq!(
            FileError::remove(from, denied()).to_string(),
            "The server isn't allowed to remove files from /downloads."
        );
    }
}
