//! File format versions (ARCHITECTURE §10). This file is the **only** home of
//! these constants: `cargo xtask changelog-check` requires a "Files and
//! profiles" changelog line whenever it changes. Formats bump only in MINOR
//! releases, and each bump adds a migration and a fixture.

use serde::{Deserialize, Serialize};

/// Kinds of versioned files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FileKind {
    /// `project.ron` inside `.llproj`
    Project,
    /// machine profile
    Machine,
    /// material × machine-instance profile
    Material,
    /// stock profile
    Stock,
    /// LED hardware profile (stub until M5)
    Led,
    /// LED controller profile (stub until M5)
    LedController,
    /// printer profile (stub until M4)
    Printer,
    /// print material profile (stub until M4)
    PrintMaterial,
}

/// A format version number.
pub type FormatVersion = u32;

impl FileKind {
    /// Every kind, for tests and tooling.
    pub const ALL: [FileKind; 8] = [
        FileKind::Project,
        FileKind::Machine,
        FileKind::Material,
        FileKind::Stock,
        FileKind::Led,
        FileKind::LedController,
        FileKind::Printer,
        FileKind::PrintMaterial,
    ];

    /// The version this build writes.
    pub const fn current(self) -> FormatVersion {
        match self {
            FileKind::Project
            | FileKind::Machine
            | FileKind::Material
            | FileKind::Stock
            | FileKind::Led
            | FileKind::LedController
            | FileKind::Printer
            | FileKind::PrintMaterial => 1,
        }
    }

    /// The oldest version this build reads (set each MINOR release to the first
    /// format of the previous minor before 1.0).
    pub const fn min_readable(self) -> FormatVersion {
        1
    }
}

/// How a file of a given format can be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readability {
    /// Current format.
    Current,
    /// Older but readable: migrate on load.
    Migrate,
    /// Newer: open read-only if it parses, with export blocked.
    NewerReadOnly,
    /// Too old for this build.
    TooOld,
}

/// Classifies a file's format against this build.
pub fn readability(kind: FileKind, format: FormatVersion) -> Readability {
    if format > kind.current() {
        Readability::NewerReadOnly
    } else if format == kind.current() {
        Readability::Current
    } else if format >= kind.min_readable() {
        Readability::Migrate
    } else {
        Readability::TooOld
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        for k in FileKind::ALL {
            assert!(k.min_readable() <= k.current());
            assert_eq!(readability(k, k.current()), Readability::Current);
            assert_eq!(readability(k, k.current() + 1), Readability::NewerReadOnly);
            assert_eq!(readability(k, 0), Readability::TooOld);
        }
    }
}
