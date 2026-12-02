mod column;
mod date;
mod error;
mod filter;
mod html;
mod request;
mod search;
mod table;
mod translations;

pub use column::{Alignment, Breakpoint, Column};
pub use date::DateRangePreset;
pub use error::Error;
pub use filter::{Filter, OptionValue};
pub use request::TableRequest;
pub use search::SearchInput;
pub use table::{SCHEMA_VERSION, Table};
pub use translations::{TRANSLATIONS_PROP, translations};

pub type Result<T> = std::result::Result<T, Error>;
