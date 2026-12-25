// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Records one whole call with fixed random numbers in `vectors/tailzap-v1.json`, and checks that
//! the code still produces exactly the same bytes. `vectors/check.py` recomputes the file from the
//! written protocol, without any code from here.
//!
//! After a deliberate change of the protocol: `UPDATE_VECTORS=1 cargo test --test vectors`.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::{Value, json};
use tz_crypto::{Entropy, LinkSecret, Role, Session, Stream, Timers};

/// Counts upwards instead of giving random numbers, and writes down what it gave.
#[derive(Default)]
struct Counting {
    next: u8,
    given: Vec<String>,
}

impl Entropy for Counting {
    fn fill(&mut self, out: &mut [u8]) {
        for byte in out.iter_mut() {
            *byte = self.next;
            self.next = self.next.wrapping_add(1);
        }
        self.given.push(hex(out));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

#[test]
fn the_protocol_has_not_changed() {
    let (offer_details, answer_details) = (b"connection details of A", b"connection details of B");
    let mut rng = Counting::default();
    let link = LinkSecret::from_bytes(std::array::from_fn(|at| 0xf0 ^ at.to_le_bytes()[0]));
    let mut a = Session::new(&link, Role::A, Timers::default());
    let mut b = Session::new(&link, Role::B, Timers::default());
    let hello = b.seal_signal(b"hello from B", &mut rng).unwrap();
    assert_eq!(a.open_signal(0, &hello).unwrap(), b"hello from B");
    for side in [&mut a, &mut b] {
        side.bind(offer_details).unwrap();
        side.bind(answer_details).unwrap();
    }
    let (mut rounds, mut frames) = (Vec::new(), Vec::new());
    for number in 1..=2_u32 {
        let now = u64::from(number - 1) * 120_000;
        let offer = match number {
            1 => a.start(&mut rng).unwrap(),
            _ => a.tick(now, &mut rng).unwrap().unwrap(),
        };
        let answer = b.receive(now, &offer, &mut rng).unwrap().send.unwrap();
        let proof = a.receive(now, &answer, &mut rng).unwrap().send.unwrap();
        let done = b.receive(now, &proof, &mut rng).unwrap().send.unwrap();
        assert!(a.receive(now, &done, &mut rng).unwrap().switched);
        rounds.push(json!({
            "offer": hex(&offer), "answer": hex(&answer), "proof": hex(&proof), "done": hex(&done),
        }));
        for (kind, stream) in [
            ("audio", Stream::Audio),
            ("video", Stream::Video),
            ("data", Stream::Data),
            ("file", Stream::File),
        ] {
            let plain = format!("{kind} of a with key {number}").into_bytes();
            let mut sealed = plain.clone();
            a.seal(now, stream, 3, &mut sealed).unwrap();
            frames.push(json!({
                "from": "a", "stream": kind, "key": number, "clear": 3,
                "plain": hex(&plain), "sealed": hex(&sealed),
            }));
            b.open(now, stream, &mut sealed).unwrap();
            assert_eq!(sealed, plain);
        }
    }
    let later = b.seal_signal(b"another route from B", &mut rng).unwrap();
    assert_eq!(a.open_signal(0, &later).unwrap(), b"another route from B");
    let now = json!({
        "about": "One call with fixed random numbers. See docs/PROTOCOL.md and vectors/check.py.",
        "link": { "secret": hex(link.as_bytes()), "fragment": link.to_fragment(), "room": link.room_id() },
        "details": { "a": hex(offer_details), "b": hex(answer_details) },
        "random": rng.given,
        "hello": hex(&hello),
        "rounds": rounds,
        "code": a.code().unwrap(),
        "frames": frames,
        "later": hex(&later),
    });
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vectors/tailzap-v1.json");
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::write(&path, format!("{now:#}\n")).unwrap();
    }
    let recorded: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert!(
        now == recorded,
        "the bytes on the wire are different from vectors/tailzap-v1.json"
    );
}
