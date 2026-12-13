//! Bambu Studio's own slice, for exact print estimates (PLAN §9.2, item 4:
//! "Bambu Studio CLI slicing for exact estimates", M10).
//!
//! The app never bundles or links Bambu Studio: it runs the owner's
//! installed copy as a separate program, on a project 3MF the app wrote,
//! and reads the times and filament it reports. This module finds the
//! program, gives the arguments, and reads its answer; running it is the
//! shell's job (only the shells start processes).
//!
//! The command (Bambu Studio's wiki, "Command Line Usage", checked Dec
//! 2026): `bambu-studio --slice 0 --export-3mf OUT.3mf IN.3mf` slices every
//! plate and writes a sliced project. The sliced project carries
//! `Metadata/slice_info.config`:
//!
//! ```xml
//! <config>
//!   <plate>
//!     <metadata key="index" value="1"/>
//!     <metadata key="prediction" value="5025"/>   <!-- seconds -->
//!     <metadata key="weight" value="40.11"/>      <!-- grams -->
//!     <filament id="1" type="PLA" color="#FFFFFF" used_m="13.07" used_g="38.99"/>
//!   </plate>
//! </config>
//! ```
//!
//! The reader takes the plate's `prediction` and `weight` from either a
//! `<metadata key=…>` child or an attribute, so a layout change between
//! versions is reported as missing data rather than read wrongly.

#![expect(
    clippy::disallowed_methods,
    reason = "ll-io reads PATH and the environment variables that locate Bambu Studio"
)]

use std::ffi::OsString;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

/// The file in a sliced project that carries the estimates.
pub const SLICE_INFO: &str = "Metadata/slice_info.config";

/// One filament's use on one plate, as Bambu Studio reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct FilamentUse {
    /// The filament slot, from 1.
    pub id: u32,
    /// Its type (`PLA`, `PETG`, …).
    pub kind: String,
    /// Its colour, `#RRGGBB` (or with alpha).
    pub colour: String,
    /// Metres used.
    pub metres: f64,
    /// Grams used.
    pub grams: f64,
}

/// One sliced plate.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    /// The plate's number, from 1.
    pub index: u32,
    /// Bambu Studio's predicted print time, seconds.
    pub seconds: u64,
    /// Grams of filament, all filaments together.
    pub grams: f64,
    /// Each filament the plate uses.
    pub filaments: Vec<FilamentUse>,
}

/// Where Bambu Studio's program usually is on this computer, most likely
/// first. On Linux and other Unixes, the names it is installed under are
/// looked for on `PATH`.
#[must_use]
pub fn default_executables() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(windows) {
        for pf in ["ProgramFiles", "ProgramW6432"] {
            out.extend(env(pf).map(|p| p.join("Bambu Studio").join("bambu-studio.exe")));
        }
    } else if cfg!(target_os = "macos") {
        for app in ["BambuStudio.app", "Bambu Studio.app"] {
            out.push(
                PathBuf::from("/Applications")
                    .join(app)
                    .join("Contents/MacOS/BambuStudio"),
            );
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["bambu-studio", "BambuStudio", "bambu-studio.exe"] {
                out.push(dir.join(name));
            }
        }
    }
    out
}

/// The first of `candidates` that is a file.
#[must_use]
pub fn find(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

/// The arguments that slice every plate of `input` into the sliced
/// project `output`.
#[must_use]
pub fn args(input: &Path, output: &Path) -> Vec<OsString> {
    vec![
        "--slice".into(),
        "0".into(),
        "--debug".into(),
        "1".into(),
        "--export-3mf".into(),
        output.as_os_str().to_owned(),
        input.as_os_str().to_owned(),
    ]
}

/// The plates in a sliced project's bytes.
///
/// # Errors
/// When the bytes aren't a 3MF, or it has no slice information (the
/// project wasn't sliced), or that information can't be read.
pub fn plates(project: &[u8]) -> Result<Vec<Plate>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(project))
        .map_err(|e| format!("the sliced project isn't a 3MF: {e}"))?;
    let mut text = String::new();
    zip.by_name(SLICE_INFO)
        .map_err(|_| {
            format!("the sliced project has no {SLICE_INFO}: Bambu Studio didn't slice it")
        })?
        .read_to_string(&mut text)
        .map_err(|e| format!("{SLICE_INFO}: {e}"))?;
    slice_info(&text)
}

/// The plates in `slice_info.config`'s text.
///
/// # Errors
/// When the text isn't XML, has no plate, or a plate lacks its time or
/// weight.
pub fn slice_info(text: &str) -> Result<Vec<Plate>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| format!("{SLICE_INFO}: {e}"))?;
    let mut out = Vec::new();
    for (i, plate) in doc
        .descendants()
        .filter(|n| n.has_tag_name("plate"))
        .enumerate()
    {
        let meta = |key: &str| -> Option<&str> {
            plate.attribute(key).or_else(|| {
                plate
                    .children()
                    .find(|c| c.has_tag_name("metadata") && c.attribute("key") == Some(key))
                    .and_then(|c| c.attribute("value"))
            })
        };
        let number = |key: &str| meta(key).and_then(|v| v.trim().parse::<f64>().ok());
        let index = meta("index")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_else(|| u32::try_from(i + 1).unwrap_or(u32::MAX));
        let seconds = number("prediction")
            .filter(|s| s.is_finite() && *s >= 0.0)
            .ok_or_else(|| format!("{SLICE_INFO}: plate {index} has no predicted time"))?;
        let filaments = plate
            .children()
            .filter(|c| c.has_tag_name("filament"))
            .map(|f| {
                let num = |k: &str| {
                    f.attribute(k)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .unwrap_or(0.0)
                };
                FilamentUse {
                    id: f
                        .attribute("id")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                    kind: f.attribute("type").unwrap_or("").to_owned(),
                    colour: f.attribute("color").unwrap_or("").to_owned(),
                    metres: num("used_m"),
                    grams: num("used_g"),
                }
            })
            .collect::<Vec<_>>();
        let grams = number("weight")
            .or_else(|| (!filaments.is_empty()).then(|| filaments.iter().map(|f| f.grams).sum()))
            .ok_or_else(|| format!("{SLICE_INFO}: plate {index} has no weight"))?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a finite, non-negative print time in seconds, rounded"
        )]
        let seconds = seconds.round() as u64;
        out.push(Plate {
            index,
            seconds,
            grams,
            filaments,
        });
    }
    if out.is_empty() {
        return Err(format!(
            "{SLICE_INFO} has no plate: Bambu Studio didn't slice the project"
        ));
    }
    Ok(out)
}

/// A time as `3 h 05 min` (or `42 min`).
#[must_use]
pub fn hours(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <header>
    <header_item key="X-BBL-Client-Type" value="slicer"/>
    <header_item key="X-BBL-Client-Version" value="02.09.01.70"/>
  </header>
  <plate>
    <metadata key="index" value="1"/>
    <metadata key="prediction" value="5025"/>
    <metadata key="weight" value="40.11"/>
    <filament id="1" tray_info_idx="GFA00" type="PLA" color="#000000" used_m="9.84" used_g="29.35"/>
    <filament id="2" tray_info_idx="GFG02" type="PETG" color="#FFFFFF" used_m="3.40" used_g="10.76"/>
  </plate>
  <plate>
    <metadata key="index" value="2"/>
    <metadata key="prediction" value="600"/>
    <filament id="1" type="PLA" color="#000000" used_m="1" used_g="3"/>
  </plate>
</config>
"##;

    #[test]
    fn reads_each_plates_time_weight_and_filaments() {
        let p = slice_info(SAMPLE).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].index, p[0].seconds), (1, 5025));
        assert!((p[0].grams - 40.11).abs() < 1e-9);
        assert_eq!(p[0].filaments.len(), 2);
        assert_eq!(p[0].filaments[1].kind, "PETG");
        assert_eq!(p[0].filaments[1].colour, "#FFFFFF");
        assert!((p[0].filaments[1].metres - 3.40).abs() < 1e-9);
        assert!((p[0].filaments[1].grams - 10.76).abs() < 1e-9);
        // No weight: the filaments' sum.
        assert!((p[1].grams - 3.0).abs() < 1e-9);
    }

    #[test]
    fn an_unsliced_project_says_so() {
        let empty = "<config><header/></config>";
        assert!(slice_info(empty).unwrap_err().contains("didn't slice"));
        let untimed = "<config><plate><metadata key=\"index\" value=\"1\"/></plate></config>";
        assert!(
            slice_info(untimed)
                .unwrap_err()
                .contains("no predicted time")
        );
    }

    #[test]
    fn reads_the_slice_from_a_project() {
        let mut bytes = Vec::new();
        {
            let mut w = zip::ZipWriter::new(Cursor::new(&mut bytes));
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("3D/3dmodel.model", o).unwrap();
            w.write_all(b"<model/>").unwrap();
            w.start_file(SLICE_INFO, o).unwrap();
            w.write_all(SAMPLE.as_bytes()).unwrap();
            w.finish().unwrap();
        }
        assert_eq!(plates(&bytes).unwrap(), slice_info(SAMPLE).unwrap());
        assert!(plates(b"not a zip").is_err());
    }

    #[test]
    fn times_read_as_hours_and_minutes() {
        assert_eq!(hours(5025), "1 h 24 min");
        assert_eq!(hours(600), "10 min");
        assert_eq!(hours(1), "1 min");
    }

    #[test]
    fn the_arguments_slice_every_plate_into_a_project() {
        let a = args(Path::new("in.3mf"), Path::new("out.3mf"));
        let s: Vec<_> = a.iter().map(|x| x.to_string_lossy().into_owned()).collect();
        assert_eq!(s[..2], ["--slice", "0"]);
        let e = s.iter().position(|x| x == "--export-3mf").unwrap();
        assert_eq!(s[e + 1], "out.3mf");
        assert_eq!(s.last().unwrap(), "in.3mf");
    }
}
