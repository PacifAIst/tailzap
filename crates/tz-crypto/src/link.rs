// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

use base64ct::{Base64UrlUnpadded, Encoding};
use zeroize::Zeroizing;

use crate::entropy::{Entropy, random};
use crate::error::LinkError;
use crate::kdf::{Root, derive, hash};

const VERSION: u8 = 1;
const CHECK: usize = 2;
const LEN: usize = 1 + 32 + CHECK;
const SALT: &[u8] = b"tailzap v1 link";

/// The secret in a tailzap link.
///
/// It is written after the `#`, a part that browsers never send to a server. Whoever holds it can
/// join the call, so it is erased from memory when dropped and never printed.
pub struct LinkSecret(Zeroizing<[u8; 32]>);

impl LinkSecret {
    /// Makes a new random secret.
    pub fn generate(rng: &mut dyn Entropy) -> Self {
        Self(random(rng))
    }

    /// Uses these bytes as the secret.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The raw secret, to hand over to the page's own encryption worker.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The text after the `#`: a version, the secret and two check bytes, in URL-safe Base64.
    #[must_use]
    pub fn to_fragment(&self) -> String {
        let mut raw = Zeroizing::new([0; LEN]);
        raw[0] = VERSION;
        raw[1..33].copy_from_slice(self.0.as_slice());
        raw[33..].copy_from_slice(&check(&self.0));
        Base64UrlUnpadded::encode_string(raw.as_slice())
    }

    /// Reads the text after the `#`.
    ///
    /// # Errors
    ///
    /// Says whether the link is damaged or made by a newer version.
    pub fn from_fragment(text: &str) -> Result<Self, LinkError> {
        let raw = Zeroizing::new(
            Base64UrlUnpadded::decode_vec(text.trim()).map_err(|_| LinkError::Damaged)?,
        );
        if raw.first().is_some_and(|v| *v > VERSION) {
            return Err(LinkError::Newer);
        }
        let secret = raw.get(1..33).and_then(|s| <[u8; 32]>::try_from(s).ok());
        let secret = Self(Zeroizing::new(secret.ok_or(LinkError::Damaged)?));
        if raw.len() != LEN || raw[0] != VERSION || raw[33..] != check(&secret.0) {
            return Err(LinkError::Damaged);
        }
        Ok(secret)
    }

    /// The name of the room, as 32 hexadecimal digits. It is the only value made from the secret
    /// that the server sees, and it says nothing about the secret.
    #[must_use]
    pub fn room_id(&self) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let id: Zeroizing<[u8; 16]> = self.derive("tailzap v1 room", b"");
        id.iter()
            .flat_map(|byte| [byte >> 4, byte & 15])
            .map(|digit| char::from(DIGITS[usize::from(digit)]))
            .collect()
    }

    /// The root that the first key round starts from.
    pub(crate) fn root(&self) -> Root {
        self.derive("tailzap v1 root 0", b"")
    }

    pub(crate) fn derive<const N: usize>(&self, label: &str, context: &[u8]) -> Zeroizing<[u8; N]> {
        derive(SALT, self.0.as_slice(), label, context)
    }
}

impl std::fmt::Debug for LinkSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkSecret(hidden)")
    }
}

/// Two bytes that catch a cut or mistyped link.
fn check(secret: &[u8; 32]) -> [u8; CHECK] {
    let h = hash("tailzap v1 link check", &[&[VERSION], secret]);
    [h[0], h[1]]
}
