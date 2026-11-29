//! # stdkit-date
//!
//! English dates and times in natural language, resolved against a reference time, with only
//! the Rust standard library (Python `dateparser`, npm `chrono-node`).
//!
//! * Relative: `today`, `tomorrow at 5pm`, `3 days ago`, `in 2 weeks`, `next friday`,
//!   `last month`, `the day after tomorrow`.
//! * Absolute: `2026-01-05`, `2026-01-05T10:30:00Z`, `1/5/2026` (month first), `Jan 5`,
//!   `January 5th, 2026`, `5 Jan 2026`, `July 2020`.
//! * Times: `5pm`, `5:30 p.m.`, `17:30`, `noon`, `midnight`, combined in either order.
//!
//! Where `dateparser` and `chrono-node` agree, so does this crate; where they differ it
//! follows `dateparser`, except that `July 2020` is the 1st of the month (as in chrono).
//!
//! ```
//! use stdkit_date::{parse, DateTime};
//! let now = DateTime::new(2026, 11, 30, 9, 41, 0).unwrap(); // a Monday
//! assert_eq!(parse("tomorrow at 5pm", now).unwrap().value.to_string(), "2026-12-01 17:00:00");
//! assert_eq!(parse("3 days ago", now).unwrap().value.to_string(), "2026-11-27 09:41:00");
//! assert_eq!(parse("next friday", now).unwrap().value.to_string(), "2026-12-04 00:00:00");
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod civil;
mod eval;
mod find;
mod grammar;
mod tokens;

pub use civil::DateTime;
pub use eval::{parse, Parsed};
pub use find::{find, Found};
