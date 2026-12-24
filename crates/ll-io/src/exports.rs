//! A piece's export folder.
//!
//! Exporting again replaces what LL Studio wrote there last time and clears
//! away the files this export no longer has: a sheet left over from a
//! seven-layer version looks just like one of the five you're about to cut.
//! Anything else in the folder is yours and is never replaced or removed. If
//! a file of yours (or one of ours you've changed since) has the name of one
//! to be written, yours is kept beside it as `NAME (yours).ext`.
//!
//! What was written is listed in [`LIST`], each file with a hash of its
//! contents.
#![expect(clippy::disallowed_methods, reason = "IO boundary: the export folder")]

use crate::atomic::write_atomic;
use crate::names::free_name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The list of the files LL Studio wrote in the folder.
pub const LIST: &str = ".ll-studio-export";

/// What [`LIST`] holds: each file (its path in the folder, `/` between
/// folders) and the hash of what was written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Written {
    files: BTreeMap<String, String>,
}

/// An export being written to its folder.
#[derive(Debug)]
pub struct Export {
    dir: PathBuf,
    before: Written,
    now: Written,
    yours: Vec<String>,
}

/// What an export did beside writing its files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Files of the last export this one doesn't have, removed.
    pub cleared: Vec<String>,
    /// Files that weren't LL Studio's (or were changed since), kept under
    /// these names.
    pub yours: Vec<String>,
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().as_str()[..32].to_owned()
}

/// Whether `name` stays inside the folder (the list is a file anyone could
/// have edited).
fn inside(name: &str) -> bool {
    use std::path::Component;
    !name.is_empty()
        && Path::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

impl Export {
    /// An export into `dir` (made when the first file is written).
    #[must_use]
    pub fn into_dir(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let before = std::fs::read_to_string(dir.join(LIST))
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            dir,
            before,
            now: Written::default(),
            yours: Vec::new(),
        }
    }

    /// The folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes one file; `name` may hold folders (`wled/board/presets.json`),
    /// made as needed.
    pub fn write(&mut self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        if !inside(name) {
            return Err(format!("{name} isn't a file in the export folder"));
        }
        let path = self.dir.join(name);
        let folder = path.parent().unwrap_or(&self.dir);
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("couldn't create {}: {e}", folder.display()))?;
        let new = hash(bytes);
        let there = match std::fs::read(&path) {
            Ok(b) => Some(hash(&b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("couldn't look at {}: {e}", path.display())),
        };
        if let Some(old) = there
            && old != new
            && self.before.files.get(name) != Some(&old)
            && self.now.files.get(name) != Some(&old)
        {
            self.set_aside(name, &path)?;
        }
        write_atomic(&path, bytes).map_err(|e| e.to_string())?;
        self.now.files.insert(name.to_owned(), new);
        Ok(path)
    }

    /// Renames a file that isn't ours to `NAME (yours).ext`.
    fn set_aside(&mut self, name: &str, path: &Path) -> Result<(), String> {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !e.contains('/') => (s, format!(".{e}")),
            _ => (name, String::new()),
        };
        let taken = |n: &str| self.dir.join(format!("{n}){ext}")).exists();
        let free = free_name(&format!("{stem} (yours"), &taken);
        let aside = format!("{free}){ext}");
        std::fs::rename(path, self.dir.join(&aside))
            .map_err(|e| format!("couldn't keep your {name} as {aside}: {e}"))?;
        self.yours.push(aside);
        Ok(())
    }

    /// Ends the export: clears away what only the last one had (if nobody
    /// changed it since) and saves the list.
    pub fn finish(mut self) -> Result<Report, String> {
        let mut report = Report {
            yours: std::mem::take(&mut self.yours),
            ..Report::default()
        };
        let before = std::mem::take(&mut self.before.files);
        for (name, was) in before {
            // Names that differ only in case are one file on most Macs and
            // on Windows.
            let written = |n: &String| n.to_lowercase() == name.to_lowercase();
            if self.now.files.keys().any(written) || !inside(&name) {
                continue;
            }
            let path = self.dir.join(&name);
            // A file that's gone, or that isn't what we wrote, is left alone.
            if !std::fs::read(&path).is_ok_and(|b| hash(&b) == was) {
                continue;
            }
            if std::fs::remove_file(&path).is_err() {
                // Open in another program: next time.
                self.now.files.insert(name, was);
                continue;
            }
            // Its folders go too once they're empty.
            for folder in Path::new(&name).ancestors().skip(1) {
                if folder.as_os_str().is_empty()
                    || std::fs::remove_dir(self.dir.join(folder)).is_err()
                {
                    break;
                }
            }
            report.cleared.push(name);
        }
        self.save_list()?;
        Ok(report)
    }

    /// Ends the export without clearing anything away: one that stopped
    /// half way, or that only adds to the folder.
    pub fn keep_all(mut self) -> Result<Report, String> {
        let before = std::mem::take(&mut self.before.files);
        for (name, was) in before {
            self.now.files.entry(name).or_insert(was);
        }
        self.save_list()?;
        Ok(Report {
            yours: std::mem::take(&mut self.yours),
            ..Report::default()
        })
    }

    fn save_list(&self) -> Result<(), String> {
        if !self.dir.is_dir() {
            return Ok(()); // nothing was written
        }
        let text = ron::ser::to_string_pretty(&self.now, ron::ser::PrettyConfig::new())
            .map_err(|e| e.to_string())?;
        write_atomic(&self.dir.join(LIST), text.as_bytes()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test.
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ll-io-exports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn files(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, at: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let e = e.unwrap();
                let name = format!("{at}{}", e.file_name().to_string_lossy());
                if e.path().is_dir() {
                    walk(&e.path(), &format!("{name}/"), out);
                } else if name != LIST {
                    out.push(name);
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, "", &mut out);
        out.sort();
        out
    }

    fn export(dir: &Path, names: &[(&str, &str)]) -> Report {
        let mut e = Export::into_dir(dir);
        for (n, text) in names {
            e.write(n, text.as_bytes()).unwrap();
        }
        e.finish().unwrap()
    }

    #[test]
    fn exporting_again_leaves_only_the_new_files() {
        let d = folder("again");
        export(
            &d,
            &[
                ("01_L7.svg", "7"),
                ("02_L6.svg", "6"),
                ("wled/a.json", "{}"),
            ],
        );
        let r = export(&d, &[("01_L5.svg", "5"), ("02_L6.svg", "six")]);
        assert_eq!(files(&d), ["01_L5.svg", "02_L6.svg"]);
        assert_eq!(r.cleared, ["01_L7.svg", "wled/a.json"]);
        assert!(r.yours.is_empty());
        assert!(!d.join("wled").exists(), "its folder went with it");
        assert_eq!(std::fs::read_to_string(d.join("02_L6.svg")).unwrap(), "six");
    }

    #[test]
    fn your_files_are_never_replaced_or_removed() {
        let d = folder("yours");
        export(&d, &[("01.lbrn2", "ours"), ("02.svg", "ours")]);
        // You set the speeds in LightBurn, and keep notes there.
        std::fs::write(d.join("01.lbrn2"), "mine").unwrap();
        std::fs::write(d.join("notes.txt"), "mine").unwrap();
        let r = export(&d, &[("01.lbrn2", "new")]);
        assert_eq!(r.yours, ["01 (yours).lbrn2"]);
        assert_eq!(r.cleared, ["02.svg"]);
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
        assert_eq!(read("01 (yours).lbrn2"), "mine");
        assert_eq!(read("01.lbrn2"), "new");
        assert_eq!(read("notes.txt"), "mine");
        // Changed again: the first one you kept stays too.
        std::fs::write(d.join("01.lbrn2"), "mine again").unwrap();
        let r = export(&d, &[("01.lbrn2", "newer")]);
        assert_eq!(r.yours, ["01 (yours 2).lbrn2"]);
        assert_eq!(read("01 (yours).lbrn2"), "mine");
        assert_eq!(read("01 (yours 2).lbrn2"), "mine again");
    }

    #[test]
    fn a_changed_leftover_stays() {
        let d = folder("leftover");
        export(&d, &[("a.svg", "ours"), ("b.svg", "ours")]);
        std::fs::write(d.join("b.svg"), "edited").unwrap();
        let r = export(&d, &[("a.svg", "ours")]);
        assert!(r.cleared.is_empty());
        assert_eq!(files(&d), ["a.svg", "b.svg"]);
    }

    #[test]
    fn a_name_that_changed_case_isnt_cleared_away() {
        let d = folder("case");
        export(&d, &[("Sheet.svg", "1")]);
        let r = export(&d, &[("sheet.svg", "1")]);
        assert!(r.cleared.is_empty());
        assert!(d.join("sheet.svg").exists());
    }

    #[test]
    fn a_folder_without_a_list_is_all_yours() {
        let d = folder("nolist");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.svg"), "from before").unwrap();
        std::fs::write(d.join("same.svg"), "same").unwrap();
        let r = export(&d, &[("a.svg", "new"), ("same.svg", "same")]);
        assert_eq!(r.yours, ["a (yours).svg"], "the same file needs no copy");
        assert_eq!(files(&d), ["a (yours).svg", "a.svg", "same.svg"]);
    }

    #[test]
    fn half_an_export_clears_nothing_and_is_still_ours() {
        let d = folder("half");
        export(&d, &[("a.svg", "1"), ("b.svg", "1")]);
        let mut e = Export::into_dir(&d);
        e.write("a.svg", b"2").unwrap();
        e.keep_all().unwrap();
        assert_eq!(files(&d), ["a.svg", "b.svg"]);
        let r = export(&d, &[("c.svg", "3")]);
        assert_eq!(r.cleared, ["a.svg", "b.svg"]);
        assert!(r.yours.is_empty());
    }

    #[test]
    fn writing_one_name_twice_keeps_the_last() {
        let d = folder("twice");
        let r = export(&d, &[("a.svg", "1"), ("a.svg", "2")]);
        assert!(r.yours.is_empty());
        assert_eq!(std::fs::read_to_string(d.join("a.svg")).unwrap(), "2");
    }

    #[test]
    fn a_doctored_list_reaches_nothing_outside_the_folder() {
        let d = folder("outside");
        let other = d.with_extension("other");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&other, "ours").unwrap();
        let name = format!("../{}", other.file_name().unwrap().to_string_lossy());
        let list = Written {
            files: BTreeMap::from([(name, hash(b"ours"))]),
        };
        std::fs::write(d.join(LIST), ron::to_string(&list).unwrap()).unwrap();
        let r = export(&d, &[("a.svg", "1")]);
        assert!(r.cleared.is_empty());
        assert!(other.exists());
        std::fs::remove_file(other).unwrap();
        let mut e = Export::into_dir(&d);
        assert!(e.write("../x.svg", b"1").is_err());
        assert!(e.write("/tmp/x.svg", b"1").is_err());
    }

    #[test]
    fn an_export_that_wrote_nothing_makes_no_folder() {
        let d = folder("nothing");
        assert_eq!(Export::into_dir(&d).finish().unwrap(), Report::default());
        assert!(!d.exists());
    }
}
