//! Keeping libraries on several computers the same, through a small server of one's own.
//!
//! Each computer holds the whole library. A round sends the changes it has made that the server
//! hasn't had, and gets the ones it hasn't seen. The latest change to each field wins, so the order
//! they arrive in doesn't matter. Pictures go separately, and only when one side lacks them.
mod protocol;

#[cfg(feature = "client")]
mod client;

pub use protocol::*;

#[cfg(feature = "client")]
pub use client::*;
