use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    BadClassFile,
    Io,
    Cycle,
    Busy,
    AlreadyDefined,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadClassDetail {
    pub text: String,
    pub raw: String,
    pub where_clause: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
    pub detail: Option<Box<BadClassDetail>>,
    pub owner: Option<crate::ClassId>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            kind,
            message: message.into(),
            detail: None,
            owner: None,
        }
    }

    pub(crate) fn bad_class(class: &str, message: impl fmt::Display) -> Error {
        Error::new(
            ErrorKind::BadClassFile,
            format!("bad class file {class}: {message}"),
        )
    }

    pub(crate) fn io(message: impl fmt::Display) -> Error {
        Error::new(ErrorKind::Io, message.to_string())
    }
}

impl From<merapi_jimage::Error> for Error {
    fn from(e: merapi_jimage::Error) -> Error {
        Error::io(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
