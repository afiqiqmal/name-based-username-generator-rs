//! Generate usernames from people's real names in any culture and script.
//!
//! ```
//! use name_based_username_generator::{Separator, UsernameGenerator};
//!
//! let generator = UsernameGenerator::new().separator(Separator::Dot);
//!
//! assert_eq!(generator.generate("José María García").unwrap(), "jose.garcia");
//! assert_eq!(generator.suggest("Ahmad Hakim bin Ismail", 3), ["ahmad.hakim", "ahmad.ismail", "a.hakim"]);
//! ```

mod data;
mod generator;
mod indic;
mod kana;
mod parser;
mod romanizer;
mod thai;

pub use generator::{Name, Separator, UsernameCheck, UsernameGenerator, UsernameUnavailable};
pub use parser::{NameOrder, NameParser, ParsedName};
pub use romanizer::{ChineseDialect, romanize, romanize_family, romanize_family_in};
