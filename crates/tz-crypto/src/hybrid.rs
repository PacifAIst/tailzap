// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! One hybrid key exchange: X25519 and ML-KEM-1024 side by side. Breaking the result needs both.

use libcrux_ml_kem::mlkem1024;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::Error;
use crate::entropy::{Entropy, random};

pub(crate) const X25519: usize = 32;
pub(crate) const KEM_KEY: usize = 1568;
pub(crate) const KEM_CIPHERTEXT: usize = 1568;
/// What A sends: an X25519 key and an ML-KEM key.
pub(crate) const OFFER: usize = X25519 + KEM_KEY;
/// What B sends back: an X25519 key and an ML-KEM ciphertext.
pub(crate) const ANSWER: usize = X25519 + KEM_CIPHERTEXT;

/// The ML-KEM secret followed by the X25519 secret.
pub(crate) type Shared = Zeroizing<[u8; 64]>;

/// A's private half. Both keys erase themselves when dropped.
pub(crate) struct Private {
    x25519: StaticSecret,
    kem: mlkem1024::MlKem1024PrivateKey,
}

/// A: makes fresh keys.
pub(crate) fn offer(rng: &mut dyn Entropy) -> (Private, Vec<u8>) {
    let x25519 = StaticSecret::from(*random::<32>(rng));
    let (kem, kem_public) = mlkem1024::generate_key_pair(*random::<64>(rng)).into_parts();
    let public = [
        PublicKey::from(&x25519).as_bytes().as_slice(),
        kem_public.as_ref(),
    ]
    .concat();
    (Private { x25519, kem }, public)
}

/// B: answers A's keys and learns the shared secret.
pub(crate) fn answer(offer: &[u8], rng: &mut dyn Entropy) -> Result<(Vec<u8>, Shared), Error> {
    if offer.len() != OFFER {
        return Err(Error::Malformed);
    }
    let (their_x25519, their_kem) = offer.split_at(X25519);
    let their_kem = mlkem1024::MlKem1024PublicKey::try_from(their_kem)
        .map_err(|_| Error::Malformed)
        .and_then(|key| {
            mlkem1024::validate_public_key(&key)
                .then_some(key)
                .ok_or(Error::Untrusted)
        })?;
    let mine = StaticSecret::from(*random::<32>(rng));
    let x25519 = agree(&mine, their_x25519)?;
    let (ciphertext, kem) = mlkem1024::encapsulate(&their_kem, *random::<32>(rng));
    let kem = Zeroizing::new(kem);
    let public = [
        PublicKey::from(&mine).as_bytes().as_slice(),
        ciphertext.as_ref(),
    ]
    .concat();
    Ok((public, join(&kem, &x25519)))
}

/// A: reads B's answer and learns the same shared secret.
pub(crate) fn finish(private: &Private, answer: &[u8]) -> Result<Shared, Error> {
    if answer.len() != ANSWER {
        return Err(Error::Malformed);
    }
    let (their_x25519, ciphertext) = answer.split_at(X25519);
    let ciphertext =
        mlkem1024::MlKem1024Ciphertext::try_from(ciphertext).map_err(|_| Error::Malformed)?;
    let x25519 = agree(&private.x25519, their_x25519)?;
    let kem = Zeroizing::new(mlkem1024::decapsulate(&private.kem, &ciphertext));
    Ok(join(&kem, &x25519))
}

/// X25519, refusing the few keys that would force a known result.
fn agree(mine: &StaticSecret, theirs: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let theirs = <[u8; 32]>::try_from(theirs).map_err(|_| Error::Malformed)?;
    let shared = mine.diffie_hellman(&PublicKey::from(theirs));
    if !shared.was_contributory() {
        return Err(Error::Untrusted);
    }
    Ok(Zeroizing::new(shared.to_bytes()))
}

fn join(kem: &[u8; 32], x25519: &[u8; 32]) -> Shared {
    let mut out = Zeroizing::new([0; 64]);
    out[..32].copy_from_slice(kem);
    out[32..].copy_from_slice(x25519);
    out
}
