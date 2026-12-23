//! What the parts of tailzap say to each other.
//!
//! - [`room`]: the page and the handshake server.
//! - [`keys`]: the page and the worker that holds the keys.
//! - [`bytes`]: how both write a message as bytes.

pub mod bytes;
pub mod keys;
pub mod room;
