use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// Transport failure (DNS, TLS, timeout...).
    Network(String),
    /// Non-success HTTP status.
    Status(u16),
    /// YouTube refused to hand out the data (age gate, region, bot check...).
    Unavailable(String),
    /// Unexpected response shape or bad user input.
    Invalid(String),
    Io(std::io::Error),
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Network(m) => write!(f, "network error: {m}"),
            Error::Status(c) => write!(f, "server returned HTTP {c}"),
            Error::Unavailable(m) => write!(f, "{m}"),
            Error::Invalid(m) => write!(f, "{m}"),
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error::Network(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Invalid(format!("bad JSON: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;
