// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

use tz_crypto::{Entropy, Error, LinkSecret, Reply, Role, Session, Stream, Timers};
use tz_wire::keys::{Order, Report};

use crate::letter::Letter;

/// The first byte of a message in the call's own channel.
const ROUND: u8 = 0;
const SAID: u8 = 1;

/// The keys of one call, and what happens with them.
#[derive(Debug, Default)]
pub struct Cipher {
    call: Option<Call>,
}

#[derive(Debug)]
struct Call {
    role: Role,
    session: Session,
    /// B: A's first key message. It waits until B knows its own connection details, because both
    /// sides mix them into the key.
    waiting: Option<Vec<u8>>,
    /// The number of the key that the page knows about.
    reported: u32,
    /// How many bytes of a video frame have to stay readable: of key frames, and of all others.
    clear: (u8, u8),
}

impl Cipher {
    /// Does what the page asks for. `now` is in milliseconds and only goes up.
    pub fn handle(&mut self, now: u64, order: Order, rng: &mut dyn Entropy) -> Vec<Report> {
        match order {
            Order::Begin { first, secret } => {
                let role = if first { Role::A } else { Role::B };
                let secret = LinkSecret::from_bytes(secret);
                self.call = Some(Call {
                    role,
                    session: Session::new(&secret, role, Timers::default()),
                    waiting: None,
                    reported: 0,
                    clear: (0, 0),
                });
                return Vec::new();
            }
            Order::End => self.call = None,
            _ => {}
        }
        self.with_call(rng, |call, rng| call.handle(now, order, rng))
    }

    /// Call this about once a second.
    pub fn tick(&mut self, now: u64, rng: &mut dyn Entropy) -> Vec<Report> {
        self.with_call(rng, |call, rng| {
            let round = call.session.tick(now, rng)?;
            Ok(round
                .map(|round| to_channel(ROUND, round))
                .into_iter()
                .collect())
        })
    }

    /// Encrypts a frame in place. If this returns false, the frame must not leave the browser.
    #[must_use]
    pub fn seal(&mut self, now: u64, stream: Stream, key_frame: bool, frame: &mut Vec<u8>) -> bool {
        self.call.as_mut().is_some_and(|call| {
            let clear = match stream {
                Stream::Video if key_frame => call.clear.0,
                Stream::Video => call.clear.1,
                Stream::Audio | Stream::Data | Stream::File => 0,
            };
            call.session.seal(now, stream, clear, frame).is_ok()
        })
    }

    /// Decrypts a frame in place. If this returns false, the frame must be dropped. The first frame
    /// with a new key can complete a key round, so there may be something to report too.
    #[must_use]
    pub fn open(
        &mut self,
        now: u64,
        stream: Stream,
        frame: &mut Vec<u8>,
        rng: &mut dyn Entropy,
    ) -> (bool, Vec<Report>) {
        let Some(call) = &mut self.call else {
            return (false, Vec::new());
        };
        let good = call.session.open(now, stream, frame).is_ok();
        (good, call.news(rng))
    }

    fn with_call(
        &mut self,
        rng: &mut dyn Entropy,
        work: impl FnOnce(&mut Call, &mut dyn Entropy) -> Result<Vec<Report>, Error>,
    ) -> Vec<Report> {
        let Some(call) = &mut self.call else {
            return Vec::new();
        };
        match work(call, rng) {
            Ok(mut reports) => {
                reports.extend(call.news(rng));
                reports
            }
            Err(Error::Untrusted) => {
                self.call = None;
                vec![Report::Refused]
            }
            // Something damaged, late or repeated. The server could send such things on purpose, so
            // they must not end a call.
            Err(_) => Vec::new(),
        }
    }
}

impl Call {
    fn handle(
        &mut self,
        now: u64,
        order: Order,
        rng: &mut dyn Entropy,
    ) -> Result<Vec<Report>, Error> {
        match order {
            Order::Details { number, text } => {
                let round = self.first_round(now, &text, rng)?;
                self.post(
                    &Letter::Details {
                        number,
                        text,
                        round,
                    },
                    rng,
                )
            }
            Order::Address(text) => self.post(&Letter::Address(text), rng),
            Order::Reroute => self.post(&Letter::Reroute, rng),
            Order::FromServer(sealed) => {
                let letter = self.session.open_signal(now, &sealed)?;
                self.read(now, Letter::unpack(&letter).ok_or(Error::Malformed)?, rng)
            }
            Order::FromChannel(message) => match message.split_first() {
                Some((&ROUND, round)) => {
                    let reply = self.session.receive(now, round, rng)?;
                    Ok(reply
                        .send
                        .map(|round| to_channel(ROUND, round))
                        .into_iter()
                        .collect())
                }
                Some((&SAID, sealed)) => {
                    let mut said = sealed.to_vec();
                    self.session.open(now, Stream::Data, &mut said)?;
                    Ok(vec![Report::Said(said)])
                }
                _ => Err(Error::Malformed),
            },
            Order::Say(mut said) => {
                self.session.seal(now, Stream::Data, 0, &mut said)?;
                Ok(vec![to_channel(SAID, said)])
            }
            Order::Give(mut piece) => {
                self.session.seal(now, Stream::File, 0, &mut piece)?;
                Ok(vec![Report::ToFiles(piece)])
            }
            Order::FromFiles(mut piece) => {
                self.session.open(now, Stream::File, &mut piece)?;
                Ok(vec![Report::Given(piece)])
            }
            Order::Begin { .. } | Order::End => Ok(Vec::new()),
        }
    }

    /// This side's connection details are known. Returns the key message that goes with them.
    fn first_round(
        &mut self,
        now: u64,
        details: &str,
        rng: &mut dyn Entropy,
    ) -> Result<Vec<u8>, Error> {
        if self.session.epoch() > 0 {
            return Ok(Vec::new());
        }
        self.session.bind(details.as_bytes())?;
        match self.role {
            Role::A => self.session.start(rng),
            Role::B => {
                self.clear = readable_bytes(details);
                let offer = self.waiting.take().ok_or(Error::OutOfOrder)?;
                let answer = self.session.receive(now, &offer, rng)?;
                answer.send.ok_or(Error::OutOfOrder)
            }
        }
    }

    /// Reads a letter from the other browser.
    fn read(
        &mut self,
        now: u64,
        letter: Letter,
        rng: &mut dyn Entropy,
    ) -> Result<Vec<Report>, Error> {
        match letter {
            Letter::Details {
                number,
                text,
                round,
            } => {
                let mut replies = Vec::new();
                if self.session.epoch() == 0 {
                    self.session.bind(text.as_bytes())?;
                    if self.role == Role::A {
                        self.clear = readable_bytes(&text);
                        let reply = self.session.receive(now, &round, rng)?;
                        replies = self.reply(reply, rng)?;
                    } else {
                        self.waiting = Some(round);
                    }
                }
                // The page comes first, so that the connection can start as early as possible.
                replies.insert(0, Report::Details { number, text });
                Ok(replies)
            }
            Letter::Address(text) => Ok(vec![Report::Address(text)]),
            Letter::Round(round) => {
                let reply = self.session.receive(now, &round, rng)?;
                self.reply(reply, rng)
            }
            Letter::Reroute => Ok(vec![Report::Reroute]),
            Letter::Settled => Ok(Vec::new()),
        }
    }

    /// The first round goes through the server, because there is no connection yet.
    fn reply(&mut self, reply: Reply, rng: &mut dyn Entropy) -> Result<Vec<Report>, Error> {
        reply.send.map_or(Ok(Vec::new()), |round| {
            self.post(&Letter::Round(round), rng)
        })
    }

    fn post(&mut self, letter: &Letter, rng: &mut dyn Entropy) -> Result<Vec<Report>, Error> {
        Ok(vec![Report::ToServer(
            self.session.seal_signal(&letter.pack(), rng)?,
        )])
    }

    /// Tells the page about a new key.
    fn news(&mut self, rng: &mut dyn Entropy) -> Vec<Report> {
        let number = self.session.epoch();
        if number == self.reported {
            return Vec::new();
        }
        self.reported = number;
        let code = self.session.code().unwrap_or_default();
        let mut reports = vec![Report::NewKey { number, code }];
        if (number, self.role) == (1, Role::A) {
            // This is A's first letter with the keys of the call. When B reads it, B stops
            // accepting anything that is only sealed with the link.
            reports.extend(self.post(&Letter::Settled, rng).unwrap_or_default());
        }
        reports
    }
}

fn to_channel(kind: u8, message: Vec<u8>) -> Report {
    let mut out = vec![kind];
    out.extend(message);
    Report::ToChannel(out)
}

/// Browsers read the first bytes of a VP8 frame to cut it into packets, so these can't be
/// encrypted. They tell the kind of frame and the size of the picture. VP9 doesn't need this.
///
/// The answer to a connection offer names the video format that both sides will use first.
fn readable_bytes(answer: &str) -> (u8, u8) {
    let video = answer
        .split("\nm=")
        .find(|part| part.starts_with("video "))
        .unwrap_or_default();
    let format = video
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(3))
        .unwrap_or_default();
    let name = format!("a=rtpmap:{format} VP8/");
    if video.lines().any(|line| line.starts_with(&name)) {
        (10, 3)
    } else {
        (0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::readable_bytes;

    #[test]
    fn only_vp8_needs_readable_bytes() {
        let answer = |first: &str| {
            format!(
                "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111 96\r\na=rtpmap:111 opus/48000/2\r\n\
                 a=rtpmap:96 VP8/90000\r\nm=video 9 UDP/TLS/RTP/SAVPF {first}\r\n\
                 a=rtpmap:96 VP8/90000\r\na=rtpmap:98 VP9/90000\r\nm=application 9 x y\r\n"
            )
        };
        assert_eq!(readable_bytes(&answer("96 98")), (10, 3));
        assert_eq!(readable_bytes(&answer("98 96")), (0, 0));
        assert_eq!(readable_bytes("v=0\r\n"), (0, 0));
    }
}
