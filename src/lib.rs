mod column;
mod date;
mod error;
mod filter;
mod html;
mod request;
mod row_action;
mod search;
mod table;
mod total;
mod translations;

pub use column::{Alignment, Breakpoint, Column};
pub use date::DateRangePreset;
pub use error::Error;
pub use filter::{Filter, OptionValue};
pub use request::TableRequest;
pub use row_action::{DEFAULT_ROW_ACTION_ICONS, Method, RowAction, Variant};
pub use search::SearchInput;
pub use table::{SCHEMA_VERSION, Table};
pub use total::Total;
pub use translations::{TRANSLATIONS_PROP, translations};

pub type Result<T> = std::result::Result<T, Error>;
