//! What the parts of tailzap say to each other.
//!
//! - [`room`]: the page and the handshake server.
//! - [`keys`]: the page and the worker that holds the keys.
//! - [`face`]: the page and the tracker that looks at the camera picture.
//! - [`files`]: the two pages, about files.
//! - [`tube`]: the two pages and the server, about films on YouTube.
//! - [`voice`]: the page and the program that changes the voice.
//! - [`bytes`]: how messages become bytes.

pub mod bytes;
pub mod face;
pub mod files;
pub mod keys;
pub mod room;
pub mod tube;
pub mod voice;
