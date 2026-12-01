mod column;
mod error;
mod html;
mod request;

pub use column::{Alignment, Breakpoint, Column};
pub use error::Error;
pub use request::TableRequest;

pub type Result<T> = std::result::Result<T, Error>;
