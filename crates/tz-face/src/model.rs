// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Reads a network from a TensorFlow Lite file.
//!
//! Such a file is a "flat buffer": tables that say where to find other tables. This reads only what
//! our three networks use.

/// The kinds of steps in our networks, by their numbers in the file.
pub(crate) mod kind {
    pub(crate) const ADD: i32 = 0;
    pub(crate) const AVERAGE: i32 = 1;
    pub(crate) const CONV: i32 = 3;
    pub(crate) const DEPTHWISE: i32 = 4;
    pub(crate) const DEQUANTIZE: i32 = 6;
    pub(crate) const LOGISTIC: i32 = 14;
    pub(crate) const MAX_POOL: i32 = 17;
    pub(crate) const MUL: i32 = 18;
    pub(crate) const RELU: i32 = 19;
    pub(crate) const RESIZE: i32 = 23;
    /// Google's own. Our network has one: it makes four points of every point.
    pub(crate) const SPECIAL: i32 = 32;
    pub(crate) const PAD: i32 = 34;
    pub(crate) const PRELU: i32 = 54;
    pub(crate) const HARD_SWISH: i32 = 117;
}

#[derive(Clone, Copy)]
struct Table<'a> {
    file: &'a [u8],
    at: usize,
}

fn bytes<const N: usize>(file: &[u8], at: usize) -> Option<[u8; N]> {
    file.get(at..at + N)?.try_into().ok()
}

/// Follows a pointer. Pointers count from where they stand.
fn follow(file: &[u8], at: usize) -> Option<usize> {
    let far = u32::from_le_bytes(bytes(file, at)?);
    at.checked_add(usize::try_from(far).ok()?)
}

impl<'a> Table<'a> {
    /// The place of a field. Fields that have their usual value are not in the file.
    fn field(self, number: usize) -> Option<usize> {
        let back = i32::from_le_bytes(bytes(self.file, self.at)?);
        let list = self.at.checked_add_signed(-isize::try_from(back).ok()?)?;
        let size = usize::from(u16::from_le_bytes(bytes(self.file, list)?));
        let place = 4 + 2 * number;
        if place >= size {
            return None;
        }
        let offset = u16::from_le_bytes(bytes(self.file, list + place)?);
        (offset != 0).then(|| self.at + usize::from(offset))
    }

    fn table(self, field: usize) -> Option<Self> {
        let at = follow(self.file, self.field(field)?)?;
        Some(Self { at, ..self })
    }

    fn number(self, field: usize) -> i32 {
        self.field(field)
            .and_then(|at| bytes(self.file, at))
            .map_or(0, i32::from_le_bytes)
    }

    fn small(self, field: usize) -> u8 {
        self.field(field)
            .and_then(|at| self.file.get(at).copied())
            .unwrap_or_default()
    }

    /// The bytes of a list whose elements have this size.
    fn list(self, field: usize, size: usize) -> &'a [u8] {
        let list = || {
            let at = follow(self.file, self.field(field)?)?;
            let count = u32::from_le_bytes(bytes(self.file, at)?);
            let long = usize::try_from(count).ok()? * size;
            self.file.get(at + 4..at + 4 + long)
        };
        list().unwrap_or_default()
    }

    fn numbers(self, field: usize) -> Vec<usize> {
        self.list(field, 4)
            .chunks_exact(4)
            .filter_map(|number| u32::from_le_bytes(number.try_into().ok()?).try_into().ok())
            .collect()
    }

    fn tables(self, field: usize) -> Vec<Self> {
        let count = self.list(field, 4).len() / 4;
        let start = self
            .field(field)
            .and_then(|at| follow(self.file, at))
            .unwrap_or_default();
        (0..count)
            .filter_map(|n| follow(self.file, start + 4 + 4 * n))
            .map(|at| Self { at, ..self })
            .collect()
    }
}

/// One step of the network.
pub(crate) struct Step<'a> {
    pub(crate) kind: i32,
    pub(crate) from: Vec<usize>,
    pub(crate) to: usize,
    options: Option<Table<'a>>,
}

impl Step<'_> {
    /// How many points the window moves from one result to the next.
    pub(crate) fn stride(&self) -> usize {
        self.options
            .map_or(1, |options| options.number(1))
            .try_into()
            .unwrap_or(1)
    }

    /// Whether windows may hang over the edge of the picture.
    pub(crate) fn hangs_over(&self) -> bool {
        self.options.is_some_and(|options| options.small(0) == 0)
    }
}

/// Something that a step reads or writes: a picture with many layers, or fixed numbers.
struct Tensor<'a> {
    shape: Vec<usize>,
    /// 0 for numbers with 32 bits, and 1 for 16 bits.
    kind: u8,
    data: &'a [u8],
}

pub(crate) struct Model<'a> {
    pub(crate) steps: Vec<Step<'a>>,
    tensors: Vec<Tensor<'a>>,
    pub(crate) input: usize,
}

impl<'a> Model<'a> {
    pub(crate) fn read(file: &'a [u8]) -> Option<Self> {
        let at = follow(file, 0)?;
        let model = Table { file, at };
        let kinds: Vec<i32> = model
            .tables(1)
            .iter()
            // Older files have the number in the first field.
            .map(|code| code.number(3).max(i32::from(code.small(0))))
            .collect();
        let buffers = model.tables(4);
        let graph = model.tables(2).into_iter().next()?;
        let tensors = graph.tables(0).into_iter().map(|tensor| {
            let buffer = usize::try_from(tensor.number(2)).ok()?;
            Some(Tensor {
                shape: tensor.numbers(0),
                kind: tensor.small(1),
                data: buffers.get(buffer)?.list(0, 1),
            })
        });
        let steps = graph.tables(3).into_iter().map(|step| {
            let kind = usize::try_from(step.number(0)).ok()?;
            Some(Step {
                kind: *kinds.get(kind)?,
                from: step.numbers(1),
                to: *step.numbers(2).first()?,
                options: step.table(4),
            })
        });
        Some(Self {
            steps: steps.collect::<Option<_>>()?,
            tensors: tensors.collect::<Option<_>>()?,
            input: *graph.numbers(1).first()?,
        })
    }

    pub(crate) fn shape(&self, tensor: usize) -> &[usize] {
        &self.tensors[tensor].shape
    }

    /// The step that writes a tensor.
    pub(crate) fn source(&self, tensor: usize) -> Option<&Step<'a>> {
        self.steps.iter().find(|step| step.to == tensor)
    }

    /// The numbers of a tensor that is fixed. Most are stored with 16 bits.
    pub(crate) fn numbers(&self, tensor: usize) -> Vec<f32> {
        let packed = match self.source(tensor) {
            Some(step) if step.kind == kind::DEQUANTIZE => step.from[0],
            _ => tensor,
        };
        let Tensor { kind, data, .. } = &self.tensors[packed];
        if *kind == 1 {
            let numbers = data.as_chunks().0.iter();
            numbers.map(|two| half(u16::from_le_bytes(*two))).collect()
        } else {
            let numbers = data.as_chunks().0.iter();
            numbers.map(|four| f32::from_le_bytes(*four)).collect()
        }
    }
}

/// A number with 16 bits: one for the sign, five for the size, and ten for the digits.
fn half(bits: u16) -> f32 {
    let (sign, size, digits) = (bits >> 15, bits >> 10 & 31, bits & 1023);
    if size == 0 {
        let tiny = f32::from(digits) / 16_777_216.0;
        return if sign == 1 { -tiny } else { tiny };
    }
    let size = if size == 31 {
        255
    } else {
        u32::from(size) + 112
    };
    f32::from_bits(u32::from(sign) << 31 | size << 23 | u32::from(digits) << 13)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::float_cmp, reason = "these numbers are exact")]
    fn small_numbers_become_large_ones() {
        for (bits, value) in [
            (0x0000, 0.0),
            (0x3c00, 1.0),
            (0xc000, -2.0),
            (0x3555, 0.333_251_95),
            (0x7bff, 65_504.0),
            (0x0001, 5.960_464_5e-8),
            (0x8400, -6.103_515_6e-5),
        ] {
            assert_eq!(half(bits), value);
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let file = crate::DETECT;
        assert!(Model::read(file).is_some());
        assert!(Model::read(&[]).is_none());
        assert!(Model::read(&file[..40]).is_none());
        assert!(Model::read(&[0xff; 64]).is_none());
    }
}
