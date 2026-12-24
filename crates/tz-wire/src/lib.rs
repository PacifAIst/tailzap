//! What the parts of tailzap say to each other.
//!
//! - [`room`]: the page and the handshake server.
//! - [`keys`]: the page and the worker that holds the keys.
//! - [`face`]: the page and the tracker that looks at the camera picture.
//! - [`files`]: the two pages, about files.
//! - [`voice`]: the page and the program that changes the voice.
//! - [`bytes`]: how messages become bytes.

pub mod bytes;
pub mod face;
pub mod files;
pub mod keys;
pub mod room;
pub mod voice;
