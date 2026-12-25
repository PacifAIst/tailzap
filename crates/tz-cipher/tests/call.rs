// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! A whole call between two ciphers, with a server in between that only sees what a server sees.

use tz_cipher::Cipher;
use tz_crypto::{Stream, SystemEntropy};
use tz_wire::keys::{Order, Report};

const SECRET: [u8; 32] = [42; 32];
const OFFER: &str = "v=0\r\na=fingerprint:sha-256 AA\r\nm=video 9 UDP/TLS/RTP/SAVPF 98 96\r\n";
const ANSWER: &str = "v=0\r\na=fingerprint:sha-256 BB\r\nm=video 9 UDP/TLS/RTP/SAVPF 98 96\r\n\
                      a=rtpmap:96 VP8/90000\r\na=rtpmap:98 VP9/90000\r\n";

struct Side {
    cipher: Cipher,
    /// What the page has learned, without the messages for the server and the channel.
    news: Vec<Report>,
}

/// Two browsers and the network between them.
struct Pair {
    sides: [Side; 2],
    /// Everything that the server has seen.
    server: Vec<Vec<u8>>,
}

impl Pair {
    fn new(secrets: [[u8; 32]; 2]) -> Self {
        let sides = [true, false].map(|first| {
            let mut cipher = Cipher::default();
            let secret = secrets[usize::from(!first)];
            cipher.handle(0, Order::Begin { first, secret }, &mut SystemEntropy);
            Side {
                cipher,
                news: Vec::new(),
            }
        });
        Self {
            sides,
            server: Vec::new(),
        }
    }

    /// Gives an order to one side and carries all messages until both sides are quiet.
    fn order(&mut self, now: u64, side: usize, order: Order) {
        let reports = self.sides[side]
            .cipher
            .handle(now, order, &mut SystemEntropy);
        self.carry(now, side, reports);
    }

    fn carry(&mut self, now: u64, from: usize, reports: Vec<Report>) {
        for report in reports {
            match report {
                Report::ToServer(message) => {
                    self.server.push(message.clone());
                    self.order(now, 1 - from, Order::FromServer(message));
                }
                Report::ToChannel(message) => {
                    self.order(now, 1 - from, Order::FromChannel(message));
                }
                Report::ToFiles(message) => {
                    self.order(now, 1 - from, Order::FromFiles(message));
                }
                Report::Details { number, text } => {
                    self.sides[from].news.push(Report::Details { number, text });
                    if from == 1 && self.sides[1].news.len() == 1 {
                        self.order(
                            now,
                            1,
                            Order::Details {
                                number: 0,
                                text: ANSWER.to_owned(),
                            },
                        );
                    }
                }
                other => self.sides[from].news.push(other),
            }
        }
    }

    fn tick(&mut self, now: u64) {
        for side in 0..2 {
            let reports = self.sides[side].cipher.tick(now, &mut SystemEntropy);
            self.carry(now, side, reports);
        }
    }

    /// Sends a frame and returns what arrives.
    fn frame(&mut self, now: u64, from: usize, stream: Stream, text: &[u8]) -> Option<Vec<u8>> {
        let mut frame = text.to_vec();
        if !self.sides[from].cipher.seal(now, stream, false, &mut frame) {
            return None;
        }
        assert!(text.is_empty() || !frame.windows(text.len()).any(|part| part == text));
        let (good, reports) =
            self.sides[1 - from]
                .cipher
                .open(now, stream, &mut frame, &mut SystemEntropy);
        self.carry(now, 1 - from, reports);
        good.then_some(frame)
    }
}

fn connected() -> Pair {
    let mut pair = Pair::new([SECRET; 2]);
    pair.order(
        0,
        0,
        Order::Details {
            number: 0,
            text: OFFER.to_owned(),
        },
    );
    pair
}

#[test]
fn a_call_from_the_first_letter_to_the_third_key() {
    let mut pair = connected();
    let [a, b] = &pair.sides;
    let [
        Report::Details { text: answer, .. },
        Report::NewKey { number: 1, code },
    ] = &a.news[..]
    else {
        panic!("{:?}", a.news)
    };
    assert_eq!(answer, ANSWER);
    assert_eq!(
        b.news,
        [
            Report::Details {
                number: 0,
                text: OFFER.to_owned()
            },
            Report::NewKey {
                number: 1,
                code: code.clone()
            }
        ]
    );
    assert_eq!(pair.server.len(), 5, "offer, answer, proof, done, settled");

    for side in &mut pair.sides {
        side.news.clear();
    }
    pair.order(1_000, 0, Order::Address("candidate from A".to_owned()));
    pair.order(1_000, 1, Order::Reroute);
    pair.order(1_000, 0, Order::Say(b"hi".to_vec()));
    pair.order(1_000, 0, Order::Give(b"piece".to_vec()));
    assert_eq!(pair.sides[0].news, [Report::Reroute]);
    assert_eq!(
        pair.sides[1].news,
        [
            Report::Address("candidate from A".to_owned()),
            Report::Said(b"hi".to_vec()),
            Report::Given(b"piece".to_vec())
        ]
    );
    for secret in ["fingerprint", "candidate", "hi"] {
        let secret = secret.as_bytes();
        let seen = |m: &Vec<u8>| secret.len() > 2 && m.windows(secret.len()).any(|p| p == secret);
        assert!(
            !pair.server.iter().any(seen),
            "the server can read {secret:?}"
        );
    }

    for second in 2..=250 {
        let now = second * 1_000;
        pair.tick(now);
        for from in 0..2 {
            for stream in [Stream::Audio, Stream::Video] {
                assert_eq!(pair.frame(now, from, stream, b"frame").unwrap(), b"frame");
            }
        }
    }
    let keys = |side: &Side| {
        let new_key = |report: &Report| match report {
            Report::NewKey { number, .. } => Some(*number),
            _ => None,
        };
        side.news.iter().filter_map(new_key).collect::<Vec<_>>()
    };
    assert_eq!(
        (keys(&pair.sides[0]), keys(&pair.sides[1])),
        (vec![2, 3], vec![2, 3])
    );
    assert_eq!(
        pair.server.len(),
        7,
        "key rounds during a call don't touch the server"
    );
}

#[test]
fn nobody_can_add_repeat_or_change_a_piece_of_a_file() {
    let mut pair = connected();
    let [a, b] = &mut pair.sides;
    let piece = Order::Give(b"a piece of a file".to_vec());
    let sent = a.cipher.handle(0, piece, &mut SystemEntropy);
    let [Report::ToFiles(sealed)] = &sent[..] else {
        panic!("{sent:?}")
    };
    let mut receive = |bytes: Vec<u8>| {
        b.cipher
            .handle(0, Order::FromFiles(bytes), &mut SystemEntropy)
    };
    for at in 0..sealed.len() {
        let mut changed = sealed.clone();
        changed[at] ^= 1;
        assert_eq!(receive(changed), [], "byte {at}");
    }
    assert_eq!(
        receive(sealed.clone()),
        [Report::Given(b"a piece of a file".to_vec())]
    );
    assert_eq!(receive(sealed.clone()), [], "the same piece again");
    // A message is not a piece of a file, although both sides have the keys of both.
    let said = b
        .cipher
        .handle(0, Order::Say(b"text".to_vec()), &mut SystemEntropy);
    let [Report::ToChannel(said)] = &said[..] else {
        panic!("{said:?}")
    };
    let order = Order::FromFiles(said[1..].to_vec());
    assert_eq!(a.cipher.handle(0, order, &mut SystemEntropy), []);
}

#[test]
fn a_new_way_in_the_middle_of_a_call() {
    let mut pair = connected();
    pair.sides[1].news.clear();
    pair.order(
        5_000,
        0,
        Order::Details {
            number: 0,
            text: "new offer".to_owned(),
        },
    );
    // B's page answers, as it did the first time.
    assert_eq!(
        pair.sides[1].news,
        [Report::Details {
            number: 0,
            text: "new offer".to_owned()
        }]
    );
    assert_eq!(
        pair.sides[0].news.last(),
        Some(&Report::Details {
            number: 0,
            text: ANSWER.to_owned()
        })
    );
    assert_eq!(
        pair.frame(5_000, 0, Stream::Audio, b"still the same key")
            .unwrap()
            .len(),
        18
    );
}

#[test]
fn no_frame_without_a_key() {
    let mut pair = Pair::new([SECRET; 2]);
    assert_eq!(pair.frame(0, 0, Stream::Video, b"frame"), None);
    pair.order(0, 0, Order::Say(b"too early".to_vec()));
    assert!(pair.server.is_empty() && pair.sides[1].news.is_empty());
    let mut pair = connected();
    pair.order(0, 0, Order::End);
    assert_eq!(pair.frame(0, 0, Stream::Video, b"frame"), None);
    assert!(
        pair.frame(0, 1, Stream::Video, b"frame").is_none(),
        "A has forgotten the keys"
    );
}

#[test]
fn another_link_gets_nowhere() {
    let mut pair = Pair::new([SECRET, [43; 32]]);
    pair.order(
        0,
        0,
        Order::Details {
            number: 0,
            text: OFFER.to_owned(),
        },
    );
    assert_eq!(pair.server.len(), 1);
    assert!(pair.sides[0].news.is_empty() && pair.sides[1].news.is_empty());
}

/// A server that holds no link can only drop, repeat, delay or damage messages.
#[test]
fn a_hostile_server_can_stop_a_call_but_not_join_it() {
    for damaged in 0..4 {
        let mut ciphers = [true, false].map(|first| {
            let mut cipher = Cipher::default();
            cipher.handle(
                0,
                Order::Begin {
                    first,
                    secret: SECRET,
                },
                &mut SystemEntropy,
            );
            cipher
        });
        let mut queue = vec![(
            0,
            ciphers[0].handle(
                0,
                Order::Details {
                    number: 0,
                    text: OFFER.to_owned(),
                },
                &mut SystemEntropy,
            ),
        )];
        let (mut count, mut keys) = (0, 0);
        while let Some((from, reports)) = queue.pop() {
            for report in reports {
                match report {
                    Report::ToServer(mut message) => {
                        if count == damaged {
                            let middle = message.len() / 2;
                            message[middle] ^= 1;
                        }
                        count += 1;
                        for _ in 0..2 {
                            let to = 1 - from;
                            let order = Order::FromServer(message.clone());
                            queue.push((to, ciphers[to].handle(0, order, &mut SystemEntropy)));
                        }
                    }
                    Report::Details { .. } if from == 1 => {
                        let order = Order::Details {
                            number: 0,
                            text: ANSWER.to_owned(),
                        };
                        queue.push((1, ciphers[1].handle(0, order, &mut SystemEntropy)));
                    }
                    Report::NewKey { .. } => keys += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(
            count,
            damaged + 1,
            "the handshake stops at the damaged message"
        );
        assert_eq!(
            keys,
            usize::from(damaged == 3),
            "only B's last message is after a key"
        );
    }
}

#[test]
fn a_different_offer_ends_the_call() {
    // Someone who holds the link sits in between and shows each side other connection details.
    let mut a = Cipher::default();
    let mut b = Cipher::default();
    a.handle(
        0,
        Order::Begin {
            first: true,
            secret: SECRET,
        },
        &mut SystemEntropy,
    );
    b.handle(
        0,
        Order::Begin {
            first: false,
            secret: SECRET,
        },
        &mut SystemEntropy,
    );
    let mut middle = tz_crypto::Session::new(
        &tz_crypto::LinkSecret::from_bytes(SECRET),
        tz_crypto::Role::B,
        tz_crypto::Timers::default(),
    );
    let mut other_a = tz_crypto::Session::new(
        &tz_crypto::LinkSecret::from_bytes(SECRET),
        tz_crypto::Role::A,
        tz_crypto::Timers::default(),
    );
    let sent = a.handle(
        0,
        Order::Details {
            number: 0,
            text: OFFER.to_owned(),
        },
        &mut SystemEntropy,
    );
    let [Report::ToServer(sealed)] = &sent[..] else {
        panic!("{sent:?}")
    };
    let mut letter = middle.open_signal(0, sealed).unwrap();
    let at = letter.windows(2).position(|part| part == b"AA").unwrap();
    letter[at..at + 2].copy_from_slice(b"XX");
    let changed = other_a.seal_signal(&letter, &mut SystemEntropy).unwrap();
    let seen = b.handle(0, Order::FromServer(changed), &mut SystemEntropy);
    assert!(matches!(&seen[..], [Report::Details { text, .. }] if text.contains("XX")));
    let answer = b.handle(
        0,
        Order::Details {
            number: 0,
            text: ANSWER.to_owned(),
        },
        &mut SystemEntropy,
    );
    let [Report::ToServer(answer)] = &answer[..] else {
        panic!("{answer:?}")
    };
    let end = a.handle(0, Order::FromServer(answer.clone()), &mut SystemEntropy);
    assert_eq!(end, [Report::Refused]);
}
