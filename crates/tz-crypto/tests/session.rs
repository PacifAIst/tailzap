// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Whole calls between two sessions, honest and otherwise.

use std::cell::Cell;

use proptest::prelude::*;
use tz_crypto::{Entropy, Error, LinkSecret, OVERHEAD, Reply, Role, Session, Stream, Timers};

/// Random numbers that are the same in every run. Never use this outside tests.
struct Fixed(u64);

impl Entropy for Fixed {
    fn fill(&mut self, out: &mut [u8]) {
        for byte in out {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888);
            *byte = self.0.to_le_bytes()[7];
        }
    }
}

const STREAMS: [Stream; 4] = [Stream::Audio, Stream::Video, Stream::Data, Stream::File];
const MINUTE: u64 = 60_000;

/// Two sessions that share a link, before any message.
fn pair() -> (Session, Session, Fixed) {
    let link = LinkSecret::from_bytes([7; 32]);
    let (mut a, mut b) = (
        Session::new(&link, Role::A, Timers::default()),
        Session::new(&link, Role::B, Timers::default()),
    );
    for side in [&mut a, &mut b] {
        side.bind(b"offer").unwrap();
        side.bind(b"answer").unwrap();
    }
    (a, b, Fixed(1))
}

/// Carries `offer` and everything after it between the two sides.
fn round(a: &mut Session, b: &mut Session, rng: &mut Fixed, now: u64, offer: &[u8]) {
    let answer = b.receive(now, offer, rng).unwrap().send.unwrap();
    let proof = a.receive(now, &answer, rng).unwrap().send.unwrap();
    let done = b.receive(now, &proof, rng).unwrap();
    assert!(done.switched);
    let end = a.receive(now, &done.send.unwrap(), rng).unwrap();
    assert_eq!(
        end,
        Reply {
            send: None,
            switched: true
        }
    );
    assert_eq!(a.epoch(), b.epoch());
}

/// Two sessions with a call in progress since time 0.
fn call() -> (Session, Session, Fixed) {
    let (mut a, mut b, mut rng) = pair();
    let offer = a.start(&mut rng).unwrap();
    round(&mut a, &mut b, &mut rng, 0, &offer);
    (a, b, rng)
}

fn sealed(from: &mut Session, now: u64, stream: Stream, text: &[u8]) -> Vec<u8> {
    let mut frame = text.to_vec();
    from.seal(now, stream, 3, &mut frame).unwrap();
    frame
}

fn opened(to: &mut Session, now: u64, stream: Stream, frame: &[u8]) -> Result<Vec<u8>, Error> {
    let mut frame = frame.to_vec();
    to.open(now, stream, &mut frame).map(|()| frame)
}

#[test]
fn an_hour_with_a_new_key_every_two_minutes() {
    let (mut a, mut b, mut rng) = call();
    let mut late: Vec<Vec<u8>> = Vec::new();
    for second in 1..=3_600 {
        let now = second * 1_000;
        assert_eq!(
            b.tick(now, &mut rng).unwrap(),
            None,
            "B never starts a round"
        );
        if let Some(offer) = a.tick(now, &mut rng).unwrap() {
            assert_eq!(second % 120, 0);
            round(&mut a, &mut b, &mut rng, now, &offer);
            // Frames from before the switch still open, in both directions.
            for frame in &late {
                assert_eq!(
                    opened(&mut b, now, Stream::Video, frame).unwrap(),
                    b"late frame"
                );
            }
        }
        late.clear();
        for stream in STREAMS {
            let frame = sealed(&mut a, now, stream, b"hello there");
            assert_eq!(frame.len(), b"hello there".len() + OVERHEAD);
            assert_eq!(&frame[..3], b"hel", "the clear bytes stay readable");
            assert_eq!(opened(&mut b, now, stream, &frame).unwrap(), b"hello there");
            let back = sealed(&mut b, now, stream, b"hi");
            assert_eq!(opened(&mut a, now, stream, &back).unwrap(), b"hi");
        }
        late.push(sealed(&mut a, now, Stream::Video, b"late frame"));
    }
    assert_eq!(a.epoch(), 31);
}

#[test]
fn nothing_leaves_before_the_first_round_is_complete() {
    let (mut a, mut b, mut rng) = pair();
    let refused = |side: &mut Session| {
        for stream in STREAMS {
            let mut frame = b"secret".to_vec();
            assert_eq!(side.seal(0, stream, 0, &mut frame), Err(Error::NoKey));
        }
        assert_eq!(side.code(), None);
    };
    let offer = a.start(&mut rng).unwrap();
    refused(&mut a);
    let answer = b.receive(0, &offer, &mut rng).unwrap().send.unwrap();
    refused(&mut b);
    let proof = a.receive(0, &answer, &mut rng).unwrap().send.unwrap();
    refused(&mut a);
    b.receive(0, &proof, &mut rng).unwrap();
    // A has not heard from B yet, so it doesn't know whether B can read its frames.
    refused(&mut a);
    let frame = sealed(&mut b, 0, Stream::Video, b"first picture");
    assert_eq!(
        opened(&mut a, 0, Stream::Video, &frame).unwrap(),
        b"first picture"
    );
    assert_eq!(
        a.epoch(),
        1,
        "B's first frame is as good as its last message"
    );
}

#[test]
fn the_last_message_may_come_after_the_first_frame() {
    let (mut a, mut b, mut rng) = call();
    let now = 2 * MINUTE;
    let offer = a.tick(now, &mut rng).unwrap().unwrap();
    let answer = b.receive(now, &offer, &mut rng).unwrap().send.unwrap();
    let proof = a.receive(now, &answer, &mut rng).unwrap().send.unwrap();
    let done = b.receive(now, &proof, &mut rng).unwrap().send.unwrap();
    let frame = sealed(&mut b, now, Stream::Audio, b"new key");
    // A still sends with the old key, and B still reads it.
    let old = sealed(&mut a, now, Stream::Audio, b"old key");
    assert_eq!(
        opened(&mut b, now, Stream::Audio, &old).unwrap(),
        b"old key"
    );
    assert_eq!(
        opened(&mut a, now, Stream::Audio, &frame).unwrap(),
        b"new key"
    );
    assert_eq!(a.epoch(), 2);
    assert_eq!(
        a.receive(now, &done, &mut rng),
        Ok(Reply {
            send: None,
            switched: false
        })
    );
}

#[test]
fn both_see_the_same_security_code() {
    let (a, b, _) = call();
    let code = a.code().unwrap();
    assert_eq!(Some(&code), b.code().as_ref());
    assert_eq!(code.len(), 7);
    let (mut a, mut b, mut rng) = call();
    let offer = a.tick(2 * MINUTE, &mut rng).unwrap().unwrap();
    round(&mut a, &mut b, &mut rng, 2 * MINUTE, &offer);
    assert_eq!(
        a.code(),
        Some(code),
        "the code does not change during a call"
    );
}

#[test]
fn another_link_does_not_work() {
    let mut rng = Fixed(1);
    let mut a = Session::new(&LinkSecret::from_bytes([7; 32]), Role::A, Timers::default());
    let mut b = Session::new(&LinkSecret::from_bytes([8; 32]), Role::B, Timers::default());
    let offer = a.start(&mut rng).unwrap();
    let hidden = a.seal_signal(&offer, &mut rng).unwrap();
    assert_eq!(b.open_signal(0, &hidden), Err(Error::Undecryptable));
    // Even if the offer gets through, the key does not match.
    let answer = b.receive(0, &offer, &mut rng).unwrap().send.unwrap();
    assert_eq!(a.receive(0, &answer, &mut rng), Err(Error::Untrusted));
    assert_eq!(
        a.start(&mut rng),
        Err(Error::Untrusted),
        "a failed session stays failed"
    );
    assert_eq!(a.seal_signal(b"x", &mut rng), Err(Error::Untrusted));
}

#[test]
fn other_connection_details_do_not_work() {
    let link = LinkSecret::from_bytes([7; 32]);
    let mut rng = Fixed(1);
    let mut a = Session::new(&link, Role::A, Timers::default());
    let mut b = Session::new(&link, Role::B, Timers::default());
    a.bind(b"offer with my fingerprint").unwrap();
    b.bind(b"offer with the fingerprint of someone in between")
        .unwrap();
    let offer = a.start(&mut rng).unwrap();
    let answer = b.receive(0, &offer, &mut rng).unwrap().send.unwrap();
    assert_eq!(a.receive(0, &answer, &mut rng), Err(Error::Untrusted));
}

/// Changes one bit of one message at a time. The two sides must never both go on, and a changed
/// message must never lead to a key.
#[test]
fn a_changed_handshake_never_gives_a_key() {
    let sizes = [5 + 32 + 32 + 1568, 5 + 32 + 1568 + 32, 5 + 32 + 32];
    for (which, size) in sizes.into_iter().enumerate() {
        let edges = [5, 36, 37, 68, 69, 100, size - 33, size - 32, size - 1];
        let places = (0..size)
            .step_by(7)
            .chain(edges.into_iter().filter(|at| *at < size));
        for (at, bit) in places.flat_map(|at| [(at, 1), (at, 0x80)]) {
            let (mut a, mut b, mut rng) = pair();
            let mut message = a.start(&mut rng).unwrap();
            for step in 0..3 {
                if step == which {
                    assert_eq!(message.len(), size);
                    message[at] ^= bit;
                }
                let to = if step == 1 { &mut a } else { &mut b };
                match to.receive(0, &message, &mut rng) {
                    Ok(Reply {
                        send: Some(next),
                        switched,
                    }) => {
                        assert!(!switched, "byte {at} of message {which} was not noticed");
                        message = next;
                    }
                    Ok(reply) => panic!("unexpected {reply:?}"),
                    Err(_) => break,
                }
            }
            assert_eq!((a.epoch(), b.epoch()), (0, 0));
        }
    }
}

#[test]
fn each_side_accepts_only_one_try_per_round() {
    let (mut a, mut b, mut rng) = pair();
    let mut other = Session::new(&LinkSecret::from_bytes([7; 32]), Role::A, Timers::default());
    let (offer, second) = (a.start(&mut rng).unwrap(), other.start(&mut rng).unwrap());
    let answer = b.receive(0, &offer, &mut rng).unwrap().send.unwrap();
    assert_eq!(b.receive(0, &second, &mut rng), Err(Error::OutOfOrder));
    assert_eq!(b.receive(0, &offer, &mut rng), Err(Error::OutOfOrder));
    assert_eq!(a.start(&mut rng), Err(Error::OutOfOrder));
    assert_eq!(
        b.start(&mut rng),
        Err(Error::OutOfOrder),
        "only A starts rounds"
    );
    a.receive(0, &answer, &mut rng).unwrap();
    assert!(a.receive(0, &answer, &mut rng).is_err());
}

#[test]
fn changed_repeated_and_misdirected_frames_are_refused() {
    let (mut a, mut b, _) = call();
    let frame = sealed(&mut a, 0, Stream::Video, b"a picture of a cat");
    for at in 0..frame.len() {
        let mut changed = frame.clone();
        changed[at] ^= 1;
        assert!(
            opened(&mut b, 0, Stream::Video, &changed).is_err(),
            "byte {at} was not noticed"
        );
    }
    assert!(
        opened(&mut b, 0, Stream::Audio, &frame).is_err(),
        "video is not audio"
    );
    assert!(
        opened(&mut a, 0, Stream::Video, &frame).is_err(),
        "not back to the sender"
    );
    let mut other_split = frame.clone();
    other_split[frame.len() - 6] = 4;
    assert!(
        opened(&mut b, 0, Stream::Video, &other_split).is_err(),
        "other clear bytes"
    );
    assert!(opened(&mut b, 0, Stream::Video, &frame).is_ok());
    assert_eq!(
        opened(&mut b, 0, Stream::Video, &frame),
        Err(Error::Replayed)
    );
    for short in 0..OVERHEAD {
        assert_eq!(
            opened(&mut b, 0, Stream::Video, &vec![1; short]),
            Err(Error::Malformed)
        );
    }
}

#[test]
fn frames_may_arrive_in_any_order() {
    let (mut a, mut b, _) = call();
    let frames: Vec<_> = (0..500_u32)
        .map(|n| sealed(&mut a, 0, Stream::Audio, &n.to_le_bytes()))
        .collect();
    for (n, frame) in frames.iter().enumerate().rev() {
        let n = u32::try_from(n).unwrap();
        assert_eq!(
            opened(&mut b, 0, Stream::Audio, frame).unwrap(),
            n.to_le_bytes()
        );
    }
}

#[test]
fn sending_stops_without_a_new_key_and_comes_back_with_one() {
    let (mut a, mut b, mut rng) = call();
    // The round starts on time, but the answer never comes back.
    let offer = a.tick(2 * MINUTE, &mut rng).unwrap().unwrap();
    let last = sealed(&mut a, 3 * MINUTE - 1, Stream::Audio, b"last");
    for side in [&mut a, &mut b] {
        for stream in STREAMS {
            assert_eq!(
                side.seal(3 * MINUTE, stream, 0, &mut vec![1]),
                Err(Error::NoKey)
            );
        }
    }
    let after = 3 * MINUTE + 10_000;
    assert!(opened(&mut b, after - 1, Stream::Audio, &last).is_ok());
    assert!(opened(&mut b, after, Stream::Audio, &last).is_err());
    // An hour later the network is back, and the same round goes on.
    round(&mut a, &mut b, &mut rng, 63 * MINUTE, &offer);
    let frame = sealed(&mut a, 63 * MINUTE, Stream::Audio, b"back again");
    assert_eq!(
        opened(&mut b, 63 * MINUTE, Stream::Audio, &frame).unwrap(),
        b"back again"
    );
}

#[test]
fn the_old_key_is_gone_after_ten_seconds() {
    for tick in [false, true] {
        let (mut a, mut b, mut rng) = call();
        let now = 2 * MINUTE;
        let old = [1, 2].map(|n| sealed(&mut a, now, Stream::Audio, &[n; 8]));
        let offer = a.tick(now, &mut rng).unwrap().unwrap();
        round(&mut a, &mut b, &mut rng, now, &offer);
        assert!(opened(&mut b, now + 9_999, Stream::Audio, &old[0]).is_ok());
        if tick {
            b.tick(now + 10_000, &mut rng).unwrap();
        }
        assert_eq!(
            opened(&mut b, now + 10_000, Stream::Audio, &old[1]),
            Err(Error::NoKey)
        );
    }
}

#[test]
fn after_the_first_round_the_link_is_no_longer_enough() {
    let (mut a, mut b, mut rng) = pair();
    let link = LinkSecret::from_bytes([7; 32]);
    let mut thief = Session::new(&link, Role::A, Timers::default());
    let signal = |from: &mut Session, to: &mut Session, message: &[u8], rng: &mut Fixed| {
        let hidden = from.seal_signal(message, rng).unwrap();
        assert!(
            !hidden
                .windows(8)
                .any(|part| message.windows(8).any(|text| text == part))
        );
        to.open_signal(0, &hidden).unwrap()
    };
    let offer = a.start(&mut rng).unwrap();
    let offer = signal(&mut a, &mut b, &offer, &mut rng);
    let answer = b.receive(0, &offer, &mut rng).unwrap().send.unwrap();
    let answer = signal(&mut b, &mut a, &answer, &mut rng);
    let proof = a.receive(0, &answer, &mut rng).unwrap().send.unwrap();
    // Messages under way during the switch still open.
    let route = a.seal_signal(b"another route", &mut rng).unwrap();
    let proof = signal(&mut a, &mut b, &proof, &mut rng);
    let done = b.receive(0, &proof, &mut rng).unwrap().send.unwrap();
    assert_eq!(
        b.open_signal(0, &route),
        Err(Error::Replayed),
        "older than the last message"
    );
    let route = a.seal_signal(b"another route", &mut rng).unwrap();
    assert_eq!(b.open_signal(0, &route).unwrap(), b"another route");
    let done = signal(&mut b, &mut a, &done, &mut rng);
    assert_eq!(
        a.epoch(),
        1,
        "B's first message with the keys of the call makes A switch"
    );
    a.receive(0, &done, &mut rng).unwrap();
    signal(&mut a, &mut b, b"and from now on only us", &mut rng);
    let hello = thief.seal_signal(b"let me in", &mut rng).unwrap();
    assert_eq!(b.open_signal(0, &hello), Err(Error::Undecryptable));
    // The server can't repeat a message either.
    let again = a.seal_signal(b"restart", &mut rng).unwrap();
    assert!(b.open_signal(0, &again).is_ok());
    assert_eq!(b.open_signal(0, &again), Err(Error::Replayed));
}

#[test]
fn links_survive_copying_and_notice_mistakes() {
    use tz_crypto::LinkError::{Damaged, Newer};
    let link = LinkSecret::generate(&mut Fixed(3));
    let text = link.to_fragment();
    assert_eq!(text.len(), 47);
    assert!(
        text.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    );
    let copy = LinkSecret::from_fragment(&format!(" {text}\n")).unwrap();
    assert_eq!(copy.as_bytes(), link.as_bytes());
    assert_eq!(copy.room_id(), link.room_id());
    assert_eq!(link.room_id().len(), 32);
    assert!(!format!("{link:?}").contains(&text[2..10]), "never printed");
    let noticed = Cell::new(0);
    for at in 0..text.len() {
        for letter in ['A', 'b', '7', '_'] {
            let mut wrong: Vec<char> = text.chars().collect();
            if wrong[at] != letter {
                wrong[at] = letter;
                let result = LinkSecret::from_fragment(&wrong.iter().collect::<String>());
                noticed.set(noticed.get() + usize::from(result.is_err()));
            }
        }
    }
    // Two check bytes miss one mistake in 65,536.
    assert!(noticed.get() >= text.len() * 3);
    for damaged in [
        "",
        "A",
        &text[..46],
        &text[1..],
        "%%%",
        &format!("{text}AAAA"),
    ] {
        assert!(
            matches!(LinkSecret::from_fragment(damaged), Err(Damaged | Newer)),
            "{damaged}"
        );
    }
    assert!(matches!(
        LinkSecret::from_fragment(&format!("Ag{}", &text[2..])),
        Err(Newer)
    ));
}

proptest! {
    /// Whatever arrives, nothing crashes and nothing gets accepted.
    #[test]
    fn noise_is_refused(noise in proptest::collection::vec(any::<u8>(), 0..2_000)) {
        let (mut a, mut b, mut rng) = call();
        for side in [&mut a, &mut b] {
            for stream in STREAMS {
                prop_assert!(side.open(0, stream, &mut noise.clone()).is_err());
            }
            prop_assert!(side.receive(0, &noise, &mut rng).is_err());
            prop_assert!(side.open_signal(0, &noise).is_err());
        }
        let (mut a, mut b, _) = pair();
        a.start(&mut rng).unwrap();
        prop_assert!(a.receive(0, &noise, &mut rng).is_err());
        prop_assert!(b.receive(0, &noise, &mut rng).is_err());
    }

    /// Any frame with any number of clear bytes comes out as it went in.
    #[test]
    fn any_frame_survives(frame in proptest::collection::vec(any::<u8>(), 0..5_000), clear: u8) {
        let (mut a, mut b, _) = call();
        let mut copy = frame.clone();
        a.seal(0, Stream::Video, clear, &mut copy).unwrap();
        prop_assert_eq!(copy.len(), frame.len() + OVERHEAD);
        b.open(0, Stream::Video, &mut copy).unwrap();
        prop_assert_eq!(copy, frame);
    }
}
