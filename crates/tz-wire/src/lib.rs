//! What the parts of tailzap say to each other.
//!
//! - [`room`]: the page and the handshake server.
//! - [`keys`]: the page and the worker that holds the keys.
//! - [`face`]: the page and the face tracker.
//! - [`bytes`]: how messages become bytes.

pub mod bytes;
pub mod face;
pub mod keys;
pub mod room;
