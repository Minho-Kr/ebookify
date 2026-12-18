//! ebookify: turn Markdown into a valid EPUB 3 and check EPUB files.

pub mod book;
pub mod check;
pub mod cover;
pub mod epub;
pub mod render;
pub mod util;

pub use book::{load_book, Book, BuildOptions, Meta};
pub use check::{check_bytes, check_file, Report};
pub use epub::write_epub;
