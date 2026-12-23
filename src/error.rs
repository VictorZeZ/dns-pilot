use std::fmt;

#[derive(Debug)]
pub enum Error {
    Command(String),
    Io(std::io::Error),
    #[cfg_attr(windows, allow(dead_code))]
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(msg) => write!(f, "{msg}"),
            Self::Io(e) => write!(f, "Could not run a system command: {e}"),
            Self::Unsupported => write!(f, "This operating system is not supported yet."),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
