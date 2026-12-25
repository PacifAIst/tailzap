// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Checks the libraries that do the maths against official numbers and against each other.

use libcrux_ml_kem::mlkem1024 as libcrux;
use ml_kem::kem::{Decapsulate, KeyExport};
use ml_kem::{DecapsulationKey, EncapsulationKey, MlKem1024};
use serde_json::Value;
use x25519_dalek::{PublicKey, StaticSecret, x25519};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn bytes<const N: usize>(test: &Value, name: &str) -> [u8; N] {
    hex(test[name].as_str().unwrap()).try_into().unwrap()
}

/// Official test values from NIST for FIPS 203, the ML-KEM standard.
#[test]
fn ml_kem_1024_matches_nist() {
    let file = include_str!("../../../vectors/mlkem1024-nist.json");
    let file: Value = serde_json::from_str(file).unwrap();
    let tests = |name: &str| file[name].as_array().unwrap().clone();
    assert_eq!(
        tests("keygen").len() + tests("encap").len() + tests("decap").len(),
        16
    );
    for test in tests("keygen") {
        let seed = [bytes::<32>(&test, "d"), bytes::<32>(&test, "z")].concat();
        let keys = libcrux::generate_key_pair(seed.try_into().unwrap());
        assert_eq!(keys.pk(), &bytes::<1568>(&test, "ek"));
        assert_eq!(keys.sk(), &bytes::<3168>(&test, "dk"));
    }
    for test in tests("encap") {
        let key = libcrux::MlKem1024PublicKey::from(bytes::<1568>(&test, "ek"));
        let (ciphertext, shared) = libcrux::encapsulate(&key, bytes(&test, "m"));
        assert_eq!(ciphertext.as_slice(), &bytes::<1568>(&test, "c"));
        assert_eq!(shared, bytes(&test, "k"));
    }
    // Some of these ciphertexts were changed on purpose. The result must be the official one too.
    for test in tests("decap") {
        let key = libcrux::MlKem1024PrivateKey::from(bytes::<3168>(&test, "dk"));
        let ciphertext = libcrux::MlKem1024Ciphertext::from(bytes::<1568>(&test, "c"));
        assert_eq!(libcrux::decapsulate(&key, &ciphertext), bytes(&test, "k"));
    }
    for test in tests("ekcheck") {
        let key = libcrux::MlKem1024PublicKey::from(bytes::<1568>(&test, "ek"));
        assert_eq!(
            libcrux::validate_public_key(&key),
            test["valid"].as_bool().unwrap()
        );
    }
}

/// The library we use and an independent one must understand each other.
#[test]
fn ml_kem_1024_matches_a_second_library() {
    for n in 0..50_u8 {
        let seed: [u8; 64] = std::array::from_fn(|at| n.wrapping_mul(31) ^ at.to_le_bytes()[0]);
        let random = [n ^ 0x5a; 32];

        let ours = libcrux::generate_key_pair(seed);
        let theirs = DecapsulationKey::<MlKem1024>::from_seed(seed.into());
        let their_public = theirs.encapsulation_key().to_bytes();
        assert_eq!(ours.pk().as_slice(), their_public.as_slice());

        let (our_ciphertext, our_shared) = libcrux::encapsulate(ours.public_key(), random);
        let (their_ciphertext, their_shared) = EncapsulationKey::<MlKem1024>::new(&their_public)
            .unwrap()
            .encapsulate_deterministic(&random.into());
        assert_eq!(our_ciphertext.as_ref(), their_ciphertext.as_slice());
        assert_eq!(our_shared.as_slice(), their_shared.as_slice());

        let crossed = theirs.decapsulate(&(*our_ciphertext.as_slice()).into());
        assert_eq!(crossed.as_slice(), our_shared.as_slice());
        let ciphertext =
            libcrux::MlKem1024Ciphertext::try_from(their_ciphertext.as_slice()).unwrap();
        assert_eq!(
            libcrux::decapsulate(ours.private_key(), &ciphertext),
            our_shared
        );
    }
}

/// The numbers of RFC 7748, sections 5.2 and 6.1.
#[test]
fn x25519_matches_rfc_7748() {
    let array = |text: &str| <[u8; 32]>::try_from(hex(text)).unwrap();
    let result = x25519(
        array("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4"),
        array("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c"),
    );
    assert_eq!(
        result,
        array("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552")
    );

    let bob = array("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb");
    let bob = StaticSecret::from(bob);
    assert_eq!(
        PublicKey::from(&bob).to_bytes(),
        array("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f")
    );
    assert_eq!(
        bob.diffie_hellman(&PublicKey::from(array(
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
        )))
        .to_bytes(),
        array("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742")
    );
}
