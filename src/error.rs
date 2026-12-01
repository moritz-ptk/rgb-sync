use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Timeout,
    Protocol(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                f.write_str("permission denied (replug the device or check the udev rules)")
            }
            Error::Io(e) if e.kind() == io::ErrorKind::NotFound => f.write_str("device disconnected"),
            Error::Io(e) => e.fmt(f),
            Error::Timeout => f.write_str("device not responding"),
            Error::Protocol(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}
