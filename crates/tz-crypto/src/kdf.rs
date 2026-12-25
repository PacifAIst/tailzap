// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Hashing and key derivation: SHA-512 and HKDF-SHA-512, always with a label.

use hkdf::Hkdf;
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

/// The key that a whole epoch hangs from.
pub(crate) type Root = Zeroizing<[u8; 64]>;
/// A hash of everything both sides have said so far.
pub(crate) type Transcript = [u8; 64];

/// SHA-512 over a label and parts. Each part goes in with its length, so no two inputs can collide
/// by moving a boundary.
pub(crate) fn hash(label: &str, parts: &[&[u8]]) -> Transcript {
    let mut h = Sha512::new();
    for part in std::iter::once(label.as_bytes()).chain(parts.iter().copied()) {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().into()
}

/// HKDF-Extract, then HKDF-Expand.
pub(crate) fn derive<const N: usize>(
    salt: &[u8],
    key: &[u8],
    label: &str,
    context: &[u8],
) -> Zeroizing<[u8; N]> {
    let mut out = Zeroizing::new([0; N]);
    Hkdf::<Sha512>::new(Some(salt), key)
        .expand_multi_info(&[label.as_bytes(), &[0], context], out.as_mut_slice())
        .expect("the output is shorter than HKDF's limit");
    out
}

/// HKDF-Expand from a root that is already uniformly random.
pub(crate) fn expand<const N: usize>(
    root: &Root,
    label: &str,
    context: &[u8],
) -> Zeroizing<[u8; N]> {
    let mut out = Zeroizing::new([0; N]);
    Hkdf::<Sha512>::from_prk(root.as_slice())
        .expect("a root is as long as the hash")
        .expand_multi_info(&[label.as_bytes(), &[0], context], out.as_mut_slice())
        .expect("the output is shorter than HKDF's limit");
    out
}

/// Compares two values in constant time.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}
