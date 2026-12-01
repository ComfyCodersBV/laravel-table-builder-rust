use std::fmt;

#[derive(Debug)]
pub enum Error {
    Query(spatie_query_builder::Error),
    Database(laravel::Error),
    Serialization(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Query(error) => write!(formatter, "invalid table query: {error}"),
            Self::Database(error) => write!(formatter, "table query failed: {error}"),
            Self::Serialization(error) => write!(formatter, "table row did not serialize: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Query(error) => Some(error),
            Self::Database(_) => None,
            Self::Serialization(error) => Some(error),
        }
    }
}

impl From<spatie_query_builder::Error> for Error {
    fn from(error: spatie_query_builder::Error) -> Self {
        Self::Query(error)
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
