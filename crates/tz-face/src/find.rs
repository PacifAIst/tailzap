// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Finds a face in the whole picture.

use tz_wire::face::Cut;

use crate::cut;
use crate::net::Net;

/// How many points along each side the network looks at.
pub(crate) const PIXELS: u16 = 128;

/// The best face that the network has found, as a cut for the other network.
///
/// The network answers for two grids. In every field it makes several guesses: how sure it is, and
/// where the face is, counted from the middle of the field.
pub(crate) fn face(net: &Net, cut: &Cut, pixels: u16) -> Option<Cut> {
    const GRIDS: [(usize, usize); 2] = [(0, 2), (1, 3)];
    // Zero means "as likely as not".
    let mut best = (0.0, None);
    for (sure, where_) in GRIDS {
        let (sure, guesses) = (net.result(sure), net.result(where_));
        for y in 0..sure.high {
            for x in 0..sure.wide {
                for (guess, sure) in sure.point(x, y).iter().enumerate() {
                    if *sure > best.0 {
                        best = (*sure, Some((guesses, [x, y], guess)));
                    }
                }
            }
        }
    }
    let (guesses, field, guess) = best.1?;
    let numbers: &[f32; 16] = guesses.point(field[0], field[1])[guess * 16..].first_chunk()?;
    let [x, y, wide, high, right_x, right_y, left_x, left_y, ..] =
        numbers.map(|n| n / f32::from(PIXELS));
    let middle = field.map(|at| (small(at) + 0.5) / small(guesses.wide));
    let place = |x: f32, y: f32| cut::place(cut, [middle[0] + x, middle[1] + y]);
    let half = [wide.max(high) / 2.0; 2];
    let corners = [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]]
        .map(|[a, b]: [f32; 2]| place(x + a * half[0], y + b * half[1]));
    let eyes = [place(right_x, right_y), place(left_x, left_y)];
    Some(Cut {
        x: place(x, y)[0],
        y: place(x, y)[1],
        size: 1.5 * (corners[1][0] - corners[0][0]).hypot(corners[1][1] - corners[0][1]),
        turn: (eyes[1][1] - eyes[0][1]).atan2(eyes[1][0] - eyes[0][0]),
        pixels,
    })
}

/// Counts are small, so they fit.
#[allow(
    clippy::cast_precision_loss,
    reason = "pictures have less than a million points"
)]
fn small(count: usize) -> f32 {
    count as f32
}
