// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Eight numbers that the processor handles together.

/// Eight numbers in memory.
pub(crate) type Eight = [f32; 8];

/// Browsers have vectors of four numbers, so eight are two of them.
#[cfg(target_arch = "wasm32")]
mod vectors {
    use core::arch::wasm32::{
        f32x4, f32x4_add, f32x4_extract_lane as lane, f32x4_lt, f32x4_mul, f32x4_pmax, f32x4_pmin,
        f32x4_splat, v128, v128_bitselect,
    };

    use super::Eight;

    #[derive(Clone, Copy)]
    pub(crate) struct Lanes(v128, v128);

    impl Lanes {
        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn load(n: &Eight) -> Self {
            Self(f32x4(n[0], n[1], n[2], n[3]), f32x4(n[4], n[5], n[6], n[7]))
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn store(self, to: &mut Eight) {
            let Self(a, b) = self;
            *to = [
                lane::<0>(a),
                lane::<1>(a),
                lane::<2>(a),
                lane::<3>(a),
                lane::<0>(b),
                lane::<1>(b),
                lane::<2>(b),
                lane::<3>(b),
            ];
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn plus(self, other: Self) -> Self {
            Self(f32x4_add(self.0, other.0), f32x4_add(self.1, other.1))
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn plus_product(self, a: Self, b: Self) -> Self {
            Self(
                f32x4_add(self.0, f32x4_mul(a.0, b.0)),
                f32x4_add(self.1, f32x4_mul(a.1, b.1)),
            )
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn plus_times(self, a: Self, number: f32) -> Self {
            let number = f32x4_splat(number);
            self.plus_product(a, Self(number, number))
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn largest(self, other: Self) -> Self {
            Self(f32x4_pmax(self.0, other.0), f32x4_pmax(self.1, other.1))
        }

        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn times(self, other: Self) -> Self {
            Self(f32x4_mul(self.0, other.0), f32x4_mul(self.1, other.1))
        }

        /// Lifts numbers below zero to zero, and cuts off what is above `most`.
        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn within(self, most: f32) -> Self {
            let (zero, most) = (f32x4_splat(0.0), f32x4_splat(most));
            Self(
                f32x4_pmin(f32x4_pmax(self.0, zero), most),
                f32x4_pmin(f32x4_pmax(self.1, zero), most),
            )
        }

        /// Multiplies the negative numbers with `slope`.
        #[inline]
        #[target_feature(enable = "simd128")]
        pub(crate) fn shrink(self, slope: Self) -> Self {
            let zero = f32x4_splat(0.0);
            let small = Self(f32x4_mul(self.0, slope.0), f32x4_mul(self.1, slope.1));
            Self(
                v128_bitselect(small.0, self.0, f32x4_lt(self.0, zero)),
                v128_bitselect(small.1, self.1, f32x4_lt(self.1, zero)),
            )
        }
    }
}

/// Everywhere else, for the tests.
#[cfg(not(target_arch = "wasm32"))]
mod vectors {
    use std::array::from_fn;

    use super::Eight;

    #[derive(Clone, Copy)]
    pub(crate) struct Lanes(Eight);

    impl Lanes {
        pub(crate) fn load(numbers: &Eight) -> Self {
            Self(*numbers)
        }

        pub(crate) fn store(self, to: &mut Eight) {
            *to = self.0;
        }

        pub(crate) fn plus(self, other: Self) -> Self {
            Self(from_fn(|n| self.0[n] + other.0[n]))
        }

        pub(crate) fn plus_product(self, a: Self, b: Self) -> Self {
            Self(from_fn(|n| self.0[n] + a.0[n] * b.0[n]))
        }

        pub(crate) fn plus_times(self, a: Self, number: f32) -> Self {
            Self(from_fn(|n| self.0[n] + a.0[n] * number))
        }

        pub(crate) fn largest(self, other: Self) -> Self {
            Self(from_fn(|n| self.0[n].max(other.0[n])))
        }

        pub(crate) fn times(self, other: Self) -> Self {
            Self(from_fn(|n| self.0[n] * other.0[n]))
        }

        pub(crate) fn within(self, most: f32) -> Self {
            Self(self.0.map(|n| n.clamp(0.0, most)))
        }

        pub(crate) fn shrink(self, slope: Self) -> Self {
            Self(from_fn(|n| {
                if self.0[n] < 0.0 {
                    self.0[n] * slope.0[n]
                } else {
                    self.0[n]
                }
            }))
        }
    }
}

pub(crate) use vectors::Lanes;
