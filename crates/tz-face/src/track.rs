//! Follows one face from picture to picture.

use tz_wire::face::{Cut, Head, Look};

use crate::cut;
use crate::find;
use crate::net::Net;
use crate::pose;
use crate::smooth::Smooth;
use crate::{DETECT, LANDMARK};

/// How many points along each side the second network looks at.
const PIXELS: u16 = 192;
/// The answer to "is this a face?". Zero means "as likely as not".
const SURE: f32 = 0.0;
/// When a hand moves in front of the face, everything stays where it was for this long, in seconds.
const PATIENCE: f32 = 0.3;

/// Finds a face, and follows it until it is gone.
pub struct Tracker {
    find: Net,
    follow: Net,
    /// Where the face was in the last picture.
    face: Option<Cut>,
    last: Option<Head>,
    /// For how long the face has been gone.
    gone: f32,
    turn: Smooth<4>,
    aim: Smooth<2>,
    far: Smooth<1>,
    near: Smooth<12>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    /// Loads both networks.
    ///
    /// # Panics
    ///
    /// Only if the files of this program are damaged.
    #[must_use]
    pub fn new() -> Self {
        Self {
            find: Net::read(DETECT).expect("our own file is complete"),
            follow: Net::read(LANDMARK).expect("our own file is complete"),
            face: None,
            last: None,
            gone: 0.0,
            turn: Smooth::new(1.2, 40.0),
            aim: Smooth::new(1.5, 120.0),
            far: Smooth::new(0.8, 25.0),
            // These belong to the person, not to the moment.
            near: Smooth::new(0.4, 0.0),
        }
    }

    /// What to cut out of the next picture, which has this size.
    #[must_use]
    pub fn cut(&self, wide: f32, high: f32) -> Cut {
        self.face.unwrap_or(Cut {
            x: wide / 2.0,
            y: high / 2.0,
            size: wide.max(high),
            turn: 0.0,
            pixels: find::PIXELS,
        })
    }

    /// Looks at a cut, given as red, green, blue and one unused byte for each point. Returns where
    /// the head is.
    pub fn look(&mut self, look: &Look, rgba: &[u8]) -> Option<Head> {
        let Look {
            cut,
            wide,
            high,
            seconds,
        } = look;
        let (wide, high, seconds) = (*wide, *high, seconds.clamp(0.005, 0.2));
        if self.face.is_none() || cut.pixels != PIXELS {
            if cut.pixels == find::PIXELS {
                self.find.see(rgba, 2.0, -1.0);
                self.find.run();
                self.face = find::face(&self.find, cut, PIXELS);
            }
            return self.wait(seconds);
        }
        self.follow.see(rgba, 1.0, 0.0);
        self.follow.run();
        if self.follow.result(0).point(0, 0)[0] < SURE {
            self.face = None;
            return self.wait(seconds);
        }
        let side = f32::from(PIXELS);
        let points: Vec<[f32; 3]> = self
            .follow
            .result(1)
            .point(0, 0)
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[x, y, z]| {
                let [x, y] = cut::place(cut, [x / side, y / side]);
                [x, y, z / side * cut.size]
            })
            .collect();
        let flat = |number: usize| [points[number][0], points[number][1]];
        // The outer corners of the eyes.
        let next = cut::around((0..points.len()).map(flat), [flat(33), flat(263)], PIXELS);
        let inside = (0.0..wide).contains(&next.x) && (0.0..high).contains(&next.y);
        let head = pose::head(&points, wide, high);
        let (true, Some(head)) = (inside && next.size > 24.0, head) else {
            self.face = None;
            return self.wait(seconds);
        };
        self.face = Some(next);
        if self.last.is_none() {
            self.turn.forget();
            self.aim.forget();
            self.far.forget();
            self.near.forget();
        }
        self.gone = 0.0;
        self.last = Some(self.calm(head, seconds));
        self.last
    }

    /// The face is not there, or not yet.
    fn wait(&mut self, seconds: f32) -> Option<Head> {
        self.gone += seconds;
        if self.gone > PATIENCE {
            self.last = None;
        }
        self.last
    }

    fn calm(&mut self, head: Head, seconds: f32) -> Head {
        let mut turn = head.turn;
        // A quaternion and its opposite mean the same turn.
        if let Some(last) = self.last
            && last.turn.iter().zip(turn).map(|(a, b)| a * b).sum::<f32>() < 0.0
        {
            turn = turn.map(|n| -n);
        }
        let turn = self.turn.next(turn, seconds);
        let length = turn.iter().map(|n| n * n).sum::<f32>().sqrt();
        // Where it is in the picture is known much better than how far away it is.
        let [x, y, z] = head.place;
        let [far] = self.far.next([(-z).ln()], seconds).map(f32::exp);
        let [x, y] = self.aim.next([x / -z, y / -z], seconds);
        let near = self.near.next(
            head.near.as_flattened().try_into().unwrap_or([0.0; 12]),
            seconds,
        );
        Head {
            turn: turn.map(|n| n / length),
            place: [x * far, y * far, -far],
            near: std::array::from_fn(|n| [near[3 * n], near[3 * n + 1], near[3 * n + 2]]),
        }
    }
}
