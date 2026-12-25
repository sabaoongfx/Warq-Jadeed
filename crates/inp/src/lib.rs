//! Reads InPage (`.inp`) documents.
//!
//! [`Document::read`] gives the pages with everything at its stored position, and the text as formatted
//! paragraphs. InPage keeps every composed line in the file, so page and line breaks are the author's own.

mod legacy_map;
mod model;
pub mod raw;
mod record_sizes;
mod text;

pub use model::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NotInPage,
    Unsupported(String),
    Damaged(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInPage => write!(f, "this isn't an InPage document"),
            Self::Unsupported(s) => write!(f, "not supported yet: {s}"),
            Self::Damaged(s) => write!(f, "the document is damaged: {s}"),
        }
    }
}
impl std::error::Error for Error {}
