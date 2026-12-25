// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Tells from the points of a face where the head is and how it is turned.

use tz_wire::face::{Head, ZOOM};

use crate::average::{FIRM, NEAR};

type V3 = [f32; 3];
type M3 = [V3; 3];

/// How to get from the average face to the one that is seen.
struct Fit {
    turn: M3,
    size: f32,
    place: V3,
}

fn sum(numbers: impl Iterator<Item = f32>) -> f32 {
    numbers.sum()
}

fn times(m: &M3, v: V3) -> V3 {
    m.map(|row| sum(row.iter().zip(v).map(|(a, b)| a * b)))
}

/// Finds the turn, size and place that bring the average face closest to the points.
fn fit(seen: impl Fn(usize) -> V3) -> Option<Fit> {
    let all = sum(FIRM.iter().map(|(_, weight, _)| *weight));
    let middle = |of: &dyn Fn(usize, V3) -> V3| -> V3 {
        std::array::from_fn(|axis| sum(FIRM.iter().map(|(n, w, p)| w * of(*n, *p)[axis])) / all)
    };
    let (there, here) = (middle(&|number, _| seen(number)), middle(&|_, point| point));
    let mut mixed = [[0.0; 3]; 3];
    let mut spread = 0.0;
    for (number, weight, point) in FIRM {
        let seen = seen(number);
        for (row, mixed) in mixed.iter_mut().enumerate() {
            for (column, mixed) in mixed.iter_mut().enumerate() {
                *mixed += weight * (seen[row] - there[row]) * (point[column] - here[column]);
            }
        }
        spread += weight * sum((0..3).map(|axis| (point[axis] - here[axis]).powi(2)));
    }
    let turn = nearest_turn(mixed)?;
    let size = sum((0..9).map(|n| turn[n / 3][n % 3] * mixed[n / 3][n % 3])) / spread;
    let moved = times(&turn, here);
    Some(Fit {
        turn,
        size,
        place: std::array::from_fn(|axis| there[axis] - size * moved[axis]),
    })
}

/// The pure turn that is closest to a matrix (Newton's method, after Higham 1986). There is none if
/// the matrix also turns things inside out.
fn nearest_turn(mut m: M3) -> Option<M3> {
    let length = sum(m.iter().flatten().map(|n| n * n)).sqrt();
    m = m.map(|row| row.map(|n| n / length));
    for _ in 0..14 {
        // Each number without its row and column.
        let rest: M3 = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let (a, b, p, q) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
                m[a][p] * m[b][q] - m[a][q] * m[b][p]
            })
        });
        let volume = sum((0..3).map(|n| m[0][n] * rest[0][n]));
        if volume.is_nan() || volume < 1e-9 {
            return None;
        }
        // Keeps the size near 1, which gets there faster.
        let grow = volume.powf(-1.0 / 3.0);
        for (row, rest) in m.iter_mut().zip(&rest) {
            for (n, rest) in row.iter_mut().zip(rest) {
                *n = 0.5 * (*n * grow + rest / (volume * grow));
            }
        }
    }
    Some(m)
}

fn quaternion(m: &M3) -> [f32; 4] {
    // Whichever of the four is the largest, so that nothing is divided by almost zero.
    let whole = m[0][0] + m[1][1] + m[2][2];
    if whole > 0.0 {
        let s = (whole + 1.0).sqrt() * 2.0;
        return [
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            s / 4.0,
        ];
    }
    let a = if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        0
    } else if m[1][1] > m[2][2] {
        1
    } else {
        2
    };
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let s = (1.0 + m[a][a] - m[b][b] - m[c][c]).max(0.0).sqrt() * 2.0;
    let mut q = [0.0; 4];
    q[a] = s / 4.0;
    q[b] = (m[a][b] + m[b][a]) / s;
    q[c] = (m[a][c] + m[c][a]) / s;
    q[3] = (m[c][b] - m[b][c]) / s;
    q
}

/// `points` are in points of the picture: x to the right, y down, and z away from the camera, counted
/// from anywhere.
pub(crate) fn head(points: &[V3], wide: f32, high: f32) -> Option<Head> {
    let zoom = ZOOM * wide.max(high);
    let seen = |number: usize| {
        let [x, y, z] = points[number];
        [x - wide / 2.0, high / 2.0 - y, -z]
    };
    // First as if the camera were far away. That tells roughly how large the head is in the picture,
    // and so how far away it is. Then again with that distance, because near things look larger.
    let flat = fit(seen)?;
    let middle = sum(FIRM.iter().map(|(n, w, _)| w * seen(*n)[2])) / sum(FIRM.iter().map(|f| f.1));
    let space = |number: usize, scale: f32| {
        let [x, y, z] = seen(number);
        let far = (zoom - (z - middle)) / scale;
        [x * far / zoom, y * far / zoom, -far]
    };
    let mut scale = flat.size;
    for _ in 0..3 {
        scale *= fit(|number| space(number, scale))?.size;
    }
    let Fit { turn, size, place } = fit(|number| space(number, scale))?;
    if !(size.is_finite() && scale > 0.0) {
        return None;
    }
    let back: M3 = std::array::from_fn(|r| std::array::from_fn(|c| turn[c][r]));
    let near = NEAR.map(|points| {
        let mut away = [0.0; 3];
        for (number, usual) in points {
            let seen = space(*number, scale);
            let here = times(
                &back,
                std::array::from_fn(|axis| (seen[axis] - place[axis]) / size),
            );
            for axis in 0..3 {
                away[axis] += here[axis] - usual[axis];
            }
        }
        #[allow(clippy::cast_precision_loss, reason = "there are five at most")]
        away.map(|sum| sum / points.len() as f32)
    });
    Some(Head {
        turn: quaternion(&turn),
        place,
        near,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How a camera sees the average face, turned and moved.
    fn view(turn: &M3, place: V3, wide: f32, high: f32) -> Vec<V3> {
        let zoom = ZOOM * wide.max(high);
        let mut points = vec![[0.0; 3]; 468];
        let place_of = |point| {
            let turned = times(turn, point);
            std::array::from_fn(|axis| turned[axis] + place[axis])
        };
        // The network measures depth in the same unit as width, at the distance of the face.
        let all = sum(FIRM.iter().map(|(_, weight, _)| *weight));
        let far = -sum(FIRM.iter().map(|(_, weight, p)| weight * place_of(*p)[2])) / all;
        let near = NEAR.iter().flat_map(|points| points.iter().copied());
        for (number, point) in FIRM.iter().map(|(n, _, p)| (*n, *p)).chain(near) {
            let [x, y, z] = place_of(point);
            let [x, y] = [x, y].map(|n| n / -z * zoom);
            points[number] = [x + wide / 2.0, high / 2.0 - y, -z * zoom / far];
        }
        points
    }

    #[test]
    fn a_face_is_found_where_it_was_put() {
        let (s, c) = 0.5_f32.sin_cos();
        let (s2, c2) = 0.2_f32.sin_cos();
        for turn in [
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            [[c, 0., s], [0., 1., 0.], [-s, 0., c]],
            [[c2, -s2, 0.], [s2, c2, 0.], [0., 0., 1.]],
            [[1., 0., 0.], [0., c2, s2], [0., -s2, c2]],
        ] {
            for place in [[0., 0., -40.], [9., -6., -55.]] {
                let head = head(&view(&turn, place, 720., 1280.), 720., 1280.).unwrap();
                let real = quaternion(&turn);
                let same = sum((0..4).map(|n| real[n] * head.turn[n])).abs();
                assert!(same > 0.9999, "{:?} instead of {real:?}", head.turn);
                for axis in 0..3 {
                    let error = (head.place[axis] - place[axis]).abs();
                    assert!(error < 0.05, "{:?} instead of {place:?}", head.place);
                }
                let far = head
                    .near
                    .iter()
                    .flatten()
                    .fold(0.0_f32, |far, n| far.max(n.abs()));
                assert!(far < 0.1, "{:?}", head.near);
            }
        }
    }

    #[test]
    fn nonsense_gives_no_head() {
        assert!(head(&vec![[0.0; 3]; 468], 720., 1280.).is_none());
        assert!(head(&vec![[f32::NAN; 3]; 468], 720., 1280.).is_none());
    }
}
