//! Canonical encoding (ARCHITECTURE §3). The **only** byte format that stage
//! keys, seeds and `IssueId`s hash.
//!
//! - Scalars: fixed-width little-endian integers; `bool` as one byte; `f64`
//!   rejected if NaN, −0 normalised to +0, then its IEEE bits LE.
//! - Enums: an explicit, stable `u16` tag chosen by the implementor, **never the
//!   declaration ordinal**, so reordering variants changes nothing.
//! - `Option`: byte 0, or byte 1 followed by the value.
//! - Sequences: `u32` element count, then each element framed.
//! - Structs: fields in declaration order, each framed as `u32` byte length ‖ bytes.
//! - Maps: in key order, as a sequence of framed (key, value) pairs.
//! - Strings: `u32` byte length ‖ UTF-8. `ElementPath`: its string form.

use crate::ids::{BandId, ElementPath, LayerId, PartId, SheetId};
use crate::units::Um;
use std::collections::{BTreeMap, BTreeSet};

/// Version of these rules; part of the engine fingerprint and every
/// `derive_key` context string.
pub const CANON_VERSION: u32 = 1;

/// A value that can't be encoded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CanonError {
    /// A NaN reached a hashed value.
    #[error("NaN can't be canonically encoded")]
    NaN,
    /// A collection or string over 4 GiB.
    #[error("value too large to frame")]
    TooLarge,
}

/// Accumulates canonical bytes.
#[derive(Debug, Default)]
pub struct Encoder {
    buf: Vec<u8>,
}

impl Encoder {
    /// An empty encoder.
    pub fn new() -> Self {
        Self::default()
    }

    /// The encoded bytes.
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }

    /// A length as the u32 that prefixes sequences (fails above u32::MAX).
    pub fn len_u32(n: usize) -> Result<u32, CanonError> {
        u32::try_from(n).map_err(|_| CanonError::TooLarge)
    }

    /// A raw `u8`.
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    /// A `u16`, LE.
    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    /// A `u32`, LE.
    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    /// A `u64`, LE.
    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    /// An `i32`, LE.
    pub fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    /// An `i64`, LE.
    pub fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    /// A `bool` as one byte.
    pub fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }
    /// An `f64`: NaN rejected, −0 → +0.
    pub fn f64(&mut self, v: f64) -> Result<(), CanonError> {
        if v.is_nan() {
            return Err(CanonError::NaN);
        }
        let v = if v == 0.0 { 0.0 } else { v };
        self.u64(v.to_bits());
        Ok(())
    }
    /// A string: `u32` length ‖ UTF-8.
    pub fn str(&mut self, s: &str) -> Result<(), CanonError> {
        self.u32(Self::len_u32(s.len())?);
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }
    /// A byte string: `u32` length ‖ bytes.
    pub fn bytes(&mut self, b: &[u8]) -> Result<(), CanonError> {
        self.u32(Self::len_u32(b.len())?);
        self.buf.extend_from_slice(b);
        Ok(())
    }
    /// An enum tag (stable, chosen by the type, never its declaration ordinal).
    pub fn tag(&mut self, tag: u16) {
        self.u16(tag);
    }
    /// One framed struct field or element: `u32` byte length ‖ bytes.
    pub fn framed(
        &mut self,
        write: impl FnOnce(&mut Encoder) -> Result<(), CanonError>,
    ) -> Result<(), CanonError> {
        let at = self.buf.len();
        self.u32(0);
        write(self)?;
        let len = Self::len_u32(self.buf.len() - at - 4)?;
        self.buf[at..at + 4].copy_from_slice(&len.to_le_bytes());
        Ok(())
    }
    /// A struct field: framed value.
    pub fn field<T: Canon + ?Sized>(&mut self, v: &T) -> Result<(), CanonError> {
        self.framed(|e| v.canon(e))
    }
}

/// A value with a canonical encoding.
pub trait Canon {
    /// Writes the canonical bytes.
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError>;
}

/// Encodes a value.
pub fn encode<T: Canon + ?Sized>(v: &T) -> Result<Vec<u8>, CanonError> {
    let mut e = Encoder::new();
    v.canon(&mut e)?;
    Ok(e.finish())
}

/// `blake3::derive_key(context, canon(value))`. Contexts must name the canon
/// version, e.g. `"ll-studio seed v1 canon1"`.
pub fn derive<T: Canon + ?Sized>(context: &str, v: &T) -> Result<[u8; 32], CanonError> {
    Ok(blake3::derive_key(context, &encode(v)?))
}

macro_rules! canon_int {
    ($($t:ident),*) => {$(
        impl Canon for $t {
            fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
                e.$t(*self);
                Ok(())
            }
        }
    )*};
}
canon_int!(u8, u16, u32, u64, i32, i64);

impl Canon for bool {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.bool(*self);
        Ok(())
    }
}
impl Canon for f64 {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.f64(*self)
    }
}
impl Canon for str {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.str(self)
    }
}
impl Canon for String {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.str(self)
    }
}
impl<T: Canon> Canon for Option<T> {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        match self {
            None => e.u8(0),
            Some(v) => {
                e.u8(1);
                v.canon(e)?;
            }
        }
        Ok(())
    }
}
impl<T: Canon> Canon for [T] {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.u32(Encoder::len_u32(self.len())?);
        self.iter().try_for_each(|v| e.field(v))
    }
}
impl<T: Canon> Canon for Vec<T> {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        self.as_slice().canon(e)
    }
}
impl<T: Canon> Canon for BTreeSet<T> {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.u32(Encoder::len_u32(self.len())?);
        self.iter().try_for_each(|v| e.field(v))
    }
}
impl<K: Canon, V: Canon> Canon for BTreeMap<K, V> {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.u32(Encoder::len_u32(self.len())?);
        self.iter().try_for_each(|(k, v)| {
            e.framed(|e| {
                e.field(k)?;
                e.field(v)
            })
        })
    }
}
impl<A: Canon, B: Canon> Canon for (A, B) {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.0)?;
        e.field(&self.1)
    }
}
impl Canon for Um {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.i32(self.get());
        Ok(())
    }
}
macro_rules! canon_id {
    ($($t:ident),*) => {$(
        impl Canon for $t {
            fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
                e.u32(self.get());
                Ok(())
            }
        }
    )*};
}
canon_id!(LayerId, BandId, PartId, SheetId);
impl Canon for ElementPath {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.str(&self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn scalar_vectors() {
        assert_eq!(hex(&encode(&7u32).unwrap()), "07000000");
        assert_eq!(hex(&encode(&-2i32).unwrap()), "feffffff");
        assert_eq!(hex(&encode(&true).unwrap()), "01");
        assert_eq!(hex(&encode(&1.5f64).unwrap()), "000000000000f83f");
        assert_eq!(encode(&-0.0f64).unwrap(), encode(&0.0f64).unwrap());
        assert_eq!(encode(&f64::NAN), Err(CanonError::NaN));
        assert_eq!(hex(&encode("ab").unwrap()), "020000006162");
    }

    #[test]
    fn compound_vectors() {
        assert_eq!(hex(&encode(&None::<u8>).unwrap()), "00");
        assert_eq!(hex(&encode(&Some(5u8)).unwrap()), "0105");
        // count 2, then each element framed (len 1, byte)
        assert_eq!(
            hex(&encode(&vec![1u8, 2]).unwrap()),
            "02000000 01000000 01 01000000 02".replace(' ', "")
        );
        let map: BTreeMap<u8, u8> = [(2, 20), (1, 10)].into_iter().collect();
        // 2 pairs in key order; each pair framed: len 10 = (4+1)+(4+1)
        assert_eq!(
            hex(&encode(&map).unwrap()),
            "02000000\
             0a000000 01000000 01 01000000 0a\
             0a000000 01000000 02 01000000 14"
                .replace(' ', "")
        );
    }

    /// Two "versions" of an enum with different declaration orders but the same
    /// tags must encode identically (ARCHITECTURE §3).
    #[test]
    fn enum_reorder_leaves_encoding_unchanged() {
        enum V1 {
            Thin,
            Island,
        }
        enum V2 {
            Island,
            Thin,
        }
        impl Canon for V1 {
            fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
                e.tag(match self {
                    V1::Thin => 10,
                    V1::Island => 11,
                });
                Ok(())
            }
        }
        impl Canon for V2 {
            fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
                e.tag(match self {
                    V2::Island => 11,
                    V2::Thin => 10,
                });
                Ok(())
            }
        }
        assert_eq!(encode(&V1::Thin).unwrap(), encode(&V2::Thin).unwrap());
        assert_eq!(encode(&V1::Island).unwrap(), encode(&V2::Island).unwrap());
    }

    #[test]
    fn framing_keeps_variable_lists_unambiguous() {
        let a = (vec![1u8, 2], vec![3u8]);
        let b = (vec![1u8], vec![2u8, 3]);
        assert_ne!(encode(&a).unwrap(), encode(&b).unwrap());
    }
}
