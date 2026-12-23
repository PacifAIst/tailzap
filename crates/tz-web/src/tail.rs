//! The cat's tail on the first page. It sways, and its tip leans towards the pointer.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_sys::{Element, PointerEvent};

use crate::dom::{Listener, by_id, document, now, window};

/// The picture is 400 by 800 units.
const ROOT: (f64, f64) = (262.0, 880.0);
const LENGTH: f64 = 960.0;
const JOINTS: u8 = 20;

/// The joints of the tail, and the direction of its tip in degrees. `time` is in seconds, `lean`
/// goes from -1 (left) to 1 (right).
fn joints(time: f64, lean: f64) -> (Vec<(f64, f64)>, f64) {
    let (mut x, mut y) = ROOT;
    let mut points = vec![(x, y)];
    let mut angle = 0.0;
    for joint in 1..=JOINTS {
        // From 0 at the root to 1 at the tip.
        let s = f64::from(joint) / f64::from(JOINTS);
        let rest = -58.0 * (2.0 * PI * 1.08 * s).sin();
        let sway = 13.0 * s * (1.5 * time - 3.2 * s).sin();
        angle = rest + sway + 24.0 * lean * s * s;
        let (sin, cos) = angle.to_radians().sin_cos();
        let step = LENGTH / f64::from(JOINTS);
        x += step * sin;
        y -= step * cos;
        points.push((x, y));
    }
    (points, angle)
}

/// A smooth line through all points, as an SVG path.
fn curve(points: &[(f64, f64)]) -> String {
    let mut path = format!("M{:.1} {:.1}", points[0].0, points[0].1);
    for at in 0..points.len() - 1 {
        let before = points[at.saturating_sub(1)];
        let (from, to) = (points[at], points[at + 1]);
        let after = points[(at + 2).min(points.len() - 1)];
        let first = (
            from.0 + (to.0 - before.0) / 6.0,
            from.1 + (to.1 - before.1) / 6.0,
        );
        let second = (
            to.0 - (after.0 - from.0) / 6.0,
            to.1 - (after.1 - from.1) / 6.0,
        );
        let _ = write!(
            path,
            "C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            first.0, first.1, second.0, second.1, to.0, to.1
        );
    }
    path
}

struct Tail {
    parts: [Element; 3],
    /// Where the pointer pulls the tip, when it last did, and where the tip is by now.
    wish: Cell<f64>,
    moved: Cell<f64>,
    lean: Cell<f64>,
    next: RefCell<Option<Closure<dyn Fn()>>>,
}

/// Draws the tail for as long as the page is open.
pub fn start() {
    let root: Element = by_id("tail");
    let part = |name: &str| {
        root.query_selector(name)
            .ok()
            .flatten()
            .expect("the tail has parts")
    };
    let tail = Rc::new(Tail {
        parts: [part(".fur"), part(".rings"), part(".tip")],
        wish: Cell::new(0.0),
        moved: Cell::new(0.0),
        lean: Cell::new(0.0),
        next: RefCell::new(None),
    });
    tail.draw(0.0);
    let calm = window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten();
    if calm.is_some_and(|query| query.matches()) {
        return;
    }
    let this = Rc::clone(&tail);
    Listener::new(&window(), "pointermove", move |event| {
        let place = root.get_bounding_client_rect();
        let x = event.unchecked_into::<PointerEvent>().client_x();
        let middle = place.left() + place.width() / 2.0;
        this.wish
            .set(((x - middle) / place.width().max(1.0)).clamp(-1.0, 1.0));
        this.moved.set(now() / 1_000.0);
    })
    .forever();
    let this = Rc::clone(&tail);
    *tail.next.borrow_mut() = Some(Closure::<dyn Fn()>::new(move || {
        let stage = document()
            .body()
            .and_then(|body| body.get_attribute("data-stage"));
        let visible = !matches!(stage.as_deref(), Some("call" | "invite"));
        if visible {
            this.draw(now() / 1_000.0);
        }
        this.ask(visible);
    }));
    tail.ask(true);
}

impl Tail {
    /// Draws again with the next picture of the screen, or looks later if the tail is not visible.
    fn ask(&self, visible: bool) {
        if let Some(next) = &*self.next.borrow() {
            let next = next.as_ref().unchecked_ref();
            let _ = if visible {
                window().request_animation_frame(next)
            } else {
                window().set_timeout_with_callback_and_timeout_and_arguments_0(next, 500)
            };
        }
    }

    fn draw(&self, time: f64) {
        self.lean
            .set(self.lean.get() + (self.wish.get() - self.lean.get()) * 0.06);
        let (points, angle) = joints(time, self.lean.get());
        let path = curve(&points);
        let tip = points[points.len() - 1];
        let [fur, rings, bolt] = &self.parts;
        let _ = fur.set_attribute("d", &path);
        let _ = rings.set_attribute("d", &path);
        let place = format!("translate({:.1} {:.1}) rotate({angle:.1})", tip.0, tip.1);
        let _ = bolt.set_attribute("transform", &place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_stays_in_the_picture() {
        for step in 0..600 {
            for lean in [-1.0, 0.0, 1.0] {
                let (points, _) = joints(f64::from(step) / 10.0, lean);
                assert_eq!(points[0], ROOT);
                for (x, y) in points {
                    assert!((-60.0..460.0).contains(&x), "x is {x}");
                    assert!((40.0..=880.0).contains(&y), "y is {y}");
                }
            }
        }
    }
}
