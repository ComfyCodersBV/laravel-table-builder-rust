mod column;
mod error;
mod filter;
mod html;
mod request;
mod search;
mod table;

pub use column::{Alignment, Breakpoint, Column};
pub use error::Error;
pub use filter::Filter;
pub use request::TableRequest;
pub use search::SearchInput;
pub use table::{SCHEMA_VERSION, Table};

pub type Result<T> = std::result::Result<T, Error>;
