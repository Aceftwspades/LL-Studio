//! Stable identities (ARCHITECTURE §3). User-addressable things carry ids,
//! never indices; `inst:N` is a deterministic generation ordinal.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::fmt;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(u32);

        impl $name {
            /// Wraps a raw id (allocated by the model, never an index).
            pub const fn new(raw: u32) -> Self {
                Self(raw)
            }
            /// The raw value.
            pub const fn get(self) -> u32 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{:x}"), self.0)
            }
        }
    };
}

id_type!(
    /// A layer's stable id (`L…`).
    LayerId,
    "L"
);
id_type!(
    /// A band's stable id (`B…`).
    BandId,
    "B"
);
id_type!(
    /// A part's stable id (`P…`).
    PartId,
    "P"
);
id_type!(
    /// A physical sheet's stable id (`S…`).
    SheetId,
    "S"
);

/// A committed model revision: strictly increasing, never reused, including
/// for undo and redo (ARCHITECTURE §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ModelRev(pub u64);

/// One step of an [`ElementPath`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PathSeg {
    /// The whole piece.
    Piece,
    /// A layer.
    Layer(LayerId),
    /// A band within a layer.
    Band(BandId),
    /// A named motif slot (e.g. `petal`).
    Motif(String),
    /// A generation ordinal inside the parent (deterministic for a seed and params).
    Inst(u32),
}

/// Where an element lives, e.g. `layer:L7f2/band:B3a1/motif:petal/inst:7`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub struct ElementPath(SmallVec<[PathSeg; 6]>);

/// A path string that didn't parse.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid element path `{0}`")]
pub struct PathError(pub String);

impl ElementPath {
    /// The piece root.
    pub fn root() -> Self {
        Self(SmallVec::new())
    }

    /// A child path with one more segment.
    #[must_use]
    pub fn child(&self, seg: PathSeg) -> Self {
        let mut p = self.clone();
        p.0.push(seg);
        p
    }

    /// The segments.
    pub fn segments(&self) -> &[PathSeg] {
        &self.0
    }

    /// Parses the string form produced by `Display`.
    pub fn parse(text: &str) -> Result<Self, PathError> {
        let err = || PathError(text.to_owned());
        if text.is_empty() {
            return Ok(Self::root());
        }
        let hex = |s: &str, prefix: char| -> Result<u32, PathError> {
            let digits = s.strip_prefix(prefix).ok_or_else(err)?;
            u32::from_str_radix(digits, 16).map_err(|_| err())
        };
        let mut out = Self::root();
        for part in text.split('/') {
            let (kind, value) = part.split_once(':').unwrap_or((part, ""));
            let seg = match kind {
                "piece" if value.is_empty() => PathSeg::Piece,
                "layer" => PathSeg::Layer(LayerId::new(hex(value, 'L')?)),
                "band" => PathSeg::Band(BandId::new(hex(value, 'B')?)),
                "motif"
                    if !value.is_empty()
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
                {
                    PathSeg::Motif(value.to_owned())
                }
                "inst" => PathSeg::Inst(value.parse().map_err(|_| err())?),
                _ => return Err(err()),
            };
            out.0.push(seg);
        }
        Ok(out)
    }
}

impl fmt::Display for ElementPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, seg) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("/")?;
            }
            match seg {
                PathSeg::Piece => f.write_str("piece")?,
                PathSeg::Layer(id) => write!(f, "layer:{id}")?,
                PathSeg::Band(id) => write!(f, "band:{id}")?,
                PathSeg::Motif(name) => write!(f, "motif:{name}")?,
                PathSeg::Inst(n) => write!(f, "inst:{n}")?,
            }
        }
        Ok(())
    }
}

/// Pipeline stages (ARCHITECTURE §4). Lives here so every `IssueCode` can name
/// the stage that produces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StageId {
    /// S1
    ResolveProfiles,
    /// S2
    Arrange,
    /// S3
    Compose,
    /// S4
    Clean,
    /// S5
    Cover,
    /// S6
    Construct,
    /// S7
    Finalize,
    /// S8
    Reveal,
    /// S9
    ValidateQuick,
    /// S10
    ValidateFull,
    /// S10b
    ValidateLayer,
    /// S11
    Glue,
    /// S12
    Nest,
    /// S13
    Export,
    /// S14
    Mesh2D,
    /// S15
    Thumbs,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_round_trips() {
        let p = ElementPath::root()
            .child(PathSeg::Layer(LayerId::new(0x7f2)))
            .child(PathSeg::Band(BandId::new(0x3a1)))
            .child(PathSeg::Motif("petal".into()))
            .child(PathSeg::Inst(7));
        let s = p.to_string();
        assert_eq!(s, "layer:L7f2/band:B3a1/motif:petal/inst:7");
        assert_eq!(ElementPath::parse(&s).unwrap(), p);
        assert_eq!(ElementPath::parse("").unwrap(), ElementPath::root());
    }

    #[test]
    fn rejects_bad_paths() {
        for bad in [
            "layer:7f2",
            "band:Bzz",
            "motif:",
            "motif:a/b c",
            "inst:x",
            "colour:red",
            "layer:L1//inst:2",
        ] {
            assert!(ElementPath::parse(bad).is_err(), "{bad}");
        }
    }
}
