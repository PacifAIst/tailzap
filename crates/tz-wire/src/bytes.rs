// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! How messages are written as bytes: `[kind 1]`, then for each part `[length 4][bytes]`.

/// Writes a message.
///
/// # Panics
///
/// Never in practice: only for parts of more than 4 GB.
#[must_use]
pub fn pack(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![kind];
    for part in parts {
        let length = u32::try_from(part.len()).expect("messages are far smaller than 4 GB");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// Reads the parts of a message that has exactly `N` of them.
#[must_use]
pub fn parts<const N: usize>(message: &[u8]) -> Option<[&[u8]; N]> {
    let mut rest = message.get(1..)?;
    let mut parts = [&[][..]; N];
    for part in &mut parts {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        (*part, rest) = after.split_at_checked(length)?;
    }
    rest.is_empty().then_some(parts)
}

/// Reads text.
#[must_use]
pub fn text(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

/// Reads a number of four bytes.
#[must_use]
pub fn number(bytes: &[u8]) -> Option<u32> {
    bytes.try_into().ok().map(u32::from_le_bytes)
}

/// Reads a message that has text as its only part.
#[must_use]
pub fn one_text(message: &[u8]) -> Option<String> {
    parts(message).and_then(|[part]| text(part))
}

/// Reads a message that has only one part.
#[must_use]
pub fn one_part(message: &[u8]) -> Option<Vec<u8>> {
    parts(message).map(|[part]| part.to_vec())
}

/// Reads a message that has only a kind.
#[must_use]
pub fn nothing(message: &[u8]) -> Option<()> {
    parts(message).map(|[]| ())
}
