// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The part of a picture that a network looks at.

use tz_wire::face::Cut;

/// Where a place in a cut is in the picture. Inside the cut, both numbers go from 0 to 1.
pub(crate) fn place(cut: &Cut, [x, y]: [f32; 2]) -> [f32; 2] {
    let (x, y) = ((x - 0.5) * cut.size, (y - 0.5) * cut.size);
    let (s, c) = cut.turn.sin_cos();
    [cut.x + x * c - y * s, cut.y + x * s + y * c]
}

/// The square around some points, turned so that the line between the eyes is level. The
/// networks want half as much again as the face itself.
pub(crate) fn around(
    points: impl Iterator<Item = [f32; 2]>,
    eyes: [[f32; 2]; 2],
    pixels: u16,
) -> Cut {
    let [right, left] = eyes;
    let turn = (left[1] - right[1]).atan2(left[0] - right[0]);
    let (s, c) = turn.sin_cos();
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for [x, y] in points {
        for (axis, value) in [x * c + y * s, y * c - x * s].into_iter().enumerate() {
            low[axis] = low[axis].min(value);
            high[axis] = high[axis].max(value);
        }
    }
    let [x, y] = [0, 1].map(|axis| f32::midpoint(low[axis], high[axis]));
    Cut {
        x: x * c - y * s,
        y: x * s + y * c,
        size: 1.5 * (high[0] - low[0]).max(high[1] - low[1]),
        turn,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_square_fits_around_its_points() {
        let cut = Cut {
            x: 200.0,
            y: 300.0,
            size: 150.0,
            turn: 0.4,
            pixels: 192,
        };
        // The inner two thirds of the cut, with the eyes on a level line.
        let corners = [[1.0, 1.0], [5.0, 1.0], [5.0, 5.0], [1.0, 5.0]]
            .map(|[x, y]: [f32; 2]| place(&cut, [x / 6.0, y / 6.0]));
        let eyes = [[0.3, 0.4], [0.7, 0.4]].map(|eye| place(&cut, eye));
        let again = around(corners.into_iter(), eyes, 192);
        for (a, b) in [
            (cut.x, again.x),
            (cut.y, again.y),
            (cut.size, again.size),
            (cut.turn, again.turn),
        ] {
            assert!((a - b).abs() < 0.01, "{again:?}");
        }
    }
}
