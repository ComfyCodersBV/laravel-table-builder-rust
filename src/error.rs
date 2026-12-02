use std::fmt;

#[derive(Debug)]
pub enum Error {
    Database(laravel::Error),
    Serialization(serde_json::Error),
    Definition(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "table query failed: {error}"),
            Self::Serialization(error) => write!(formatter, "table row did not serialize: {error}"),
            Self::Definition(problem) => write!(formatter, "invalid table definition: {problem}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(_) | Self::Definition(_) => None,
            Self::Serialization(error) => Some(error),
        }
    }
}

impl From<laravel::Error> for Error {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}
