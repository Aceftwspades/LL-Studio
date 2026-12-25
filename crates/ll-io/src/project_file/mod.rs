//! `.llproj` files (ARCHITECTURE §10, ADR-0006): a zip holding
//!
//! | Entry | Contents |
//! |---|---|
//! | `project.ron` | the project model (migrated) |
//! | `history.ron` | acknowledgements + the earlier designs with a star (migrated with the model) |
//! | `sources/…` | imported files, verbatim |
//! | `exports.ron` | hashes of exported files (from S13) |
//!
//! No geometry is stored in the file. Writing is deterministic: fixed entry
//! order, fixed timestamps, fixed compression level. So the same document
//! gives the same bytes on every platform.

pub mod migrate;

use ll_model::format::{FileKind, Readability, readability};
use ll_model::history::History;
use ll_model::issue::IssueId;
use ll_model::project::{Ack, Document, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::write::SimpleFileOptions;

/// Why a project file couldn't be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ProjectFileError {
    /// Not a zip, or a damaged one.
    #[error("this isn't an LL Studio project, or the file is damaged ({0})")]
    Container(String),
    /// A required entry is missing.
    #[error("the project file has no `{0}`")]
    Missing(&'static str),
    /// RON didn't parse.
    #[error("`{entry}` couldn't be read: {message}")]
    Parse {
        /// Entry name.
        entry: &'static str,
        /// Parser message.
        message: String,
    },
    /// Older than this build reads (before 1.0: older than the previous minor).
    #[error(
        "this project uses format {format}, which this version can't open; open it with an older LL Studio release first and save it again"
    )]
    TooOld {
        /// The file's format.
        format: u32,
    },
    /// Newer than this build and not parseable.
    #[error(
        "this project was made with a newer LL Studio (format {format}); update LL Studio to open it"
    )]
    TooNew {
        /// The file's format.
        format: u32,
    },
    /// Serialisation failed.
    #[error("couldn't write the project: {0}")]
    Write(String),
}

/// `history.ron`: what lives outside undo, in a versioned envelope.
#[derive(Debug, Serialize, Deserialize)]
struct HistoryFile {
    format: u32,
    acks: BTreeMap<IssueId, Ack>,
    history: History,
}

/// A loaded project and how it may be used.
#[derive(Debug)]
pub struct Loaded {
    /// The document.
    pub document: Document,
    /// `NewerReadOnly` means: open read-only, export blocked.
    pub readability: Readability,
    /// Imported source files, verbatim.
    pub sources: BTreeMap<String, Vec<u8>>,
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644)
        // zip records the writer's OS (DOS on Windows, Unix elsewhere) unless told:
        // pin it so the bytes are identical everywhere (caught by the cross-OS test).
        .system(zip::System::Unix)
}

fn ron_config() -> ron::ser::PrettyConfig {
    ron::ser::PrettyConfig::new()
        .indentor("  ".to_owned())
        .new_line("\n".to_owned())
}

/// Serialises a document (plus verbatim sources) to `.llproj` bytes.
pub fn to_bytes(
    doc: &Document,
    sources: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, ProjectFileError> {
    let werr = |e: &dyn std::fmt::Display| ProjectFileError::Write(e.to_string());
    let project = ron::ser::to_string_pretty(&*doc.project, ron_config()).map_err(|e| werr(&e))?;
    let history = HistoryFile {
        format: FileKind::Project.current(),
        acks: doc.acks.clone(),
        history: doc.history.starred(),
    };
    let history = ron::ser::to_string_pretty(&history, ron_config()).map_err(|e| werr(&e))?;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        ("project.ron", project.as_bytes()),
        ("history.ron", history.as_bytes()),
    ] {
        zip.start_file(name, options()).map_err(|e| werr(&e))?;
        zip.write_all(body).map_err(|e| werr(&e))?;
    }
    for (name, body) in sources {
        zip.start_file(format!("sources/{name}"), options())
            .map_err(|e| werr(&e))?;
        zip.write_all(body).map_err(|e| werr(&e))?;
    }
    Ok(zip.finish().map_err(|e| werr(&e))?.into_inner())
}

fn read_entry(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &'static str,
) -> Result<Option<String>, ProjectFileError> {
    let mut file = match archive.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(ProjectFileError::Container(e.to_string())),
    };
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|e| ProjectFileError::Container(e.to_string()))?;
    Ok(Some(text))
}

/// Reads `.llproj` bytes, migrating older formats.
pub fn from_bytes(bytes: &[u8]) -> Result<Loaded, ProjectFileError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ProjectFileError::Container(e.to_string()))?;
    let project_text =
        read_entry(&mut archive, "project.ron")?.ok_or(ProjectFileError::Missing("project.ron"))?;
    let format =
        migrate::peek_format(&project_text).map_err(|message| ProjectFileError::Parse {
            entry: "project.ron",
            message,
        })?;
    let state = readability(FileKind::Project, format);
    let project_text = match state {
        Readability::TooOld => return Err(ProjectFileError::TooOld { format }),
        Readability::Migrate => {
            migrate::project(&project_text, format).map_err(|message| ProjectFileError::Parse {
                entry: "project.ron",
                message,
            })?
        }
        Readability::Current | Readability::NewerReadOnly => project_text,
    };
    let project: Project = match ron::from_str(&project_text) {
        Ok(p) => p,
        Err(_) if state == Readability::NewerReadOnly => {
            return Err(ProjectFileError::TooNew { format });
        }
        Err(e) => {
            return Err(ProjectFileError::Parse {
                entry: "project.ron",
                message: e.to_string(),
            });
        }
    };
    let (acks, history) = match read_entry(&mut archive, "history.ron")? {
        None => (BTreeMap::new(), History::default()),
        Some(text) => {
            let h: HistoryFile = ron::from_str(&text).map_err(|e| ProjectFileError::Parse {
                entry: "history.ron",
                message: e.to_string(),
            })?;
            (h.acks, h.history)
        }
    };
    let mut sources = BTreeMap::new();
    for i in 0..archive.len() {
        let mut f = archive
            .by_index(i)
            .map_err(|e| ProjectFileError::Container(e.to_string()))?;
        if let Some(name) = f
            .name()
            .ok()
            .and_then(|n| n.strip_prefix("sources/").map(str::to_owned))
        {
            let mut body = Vec::new();
            f.read_to_end(&mut body)
                .map_err(|e| ProjectFileError::Container(e.to_string()))?;
            sources.insert(name, body);
        }
    }
    Ok(Loaded {
        document: Document {
            project: Arc::new(project),
            acks,
            history,
        },
        readability: state,
        sources,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../ll-engine/tests/sample_project.ron");

    fn doc() -> Document {
        let mut doc = Document::new(ron::from_str(SAMPLE).unwrap());
        doc.acks.insert(
            IssueId([5; 32]),
            Ack {
                at: "2026-11-23T09:00".into(),
            },
        );
        doc
    }

    #[test]
    fn round_trips_with_acks_and_sources() {
        let mut sources = BTreeMap::new();
        sources.insert("memo.m4a".to_owned(), vec![0, 1, 2, 255]);
        let bytes = to_bytes(&doc(), &sources).unwrap();
        let loaded = from_bytes(&bytes).unwrap();
        assert_eq!(loaded.document, doc());
        assert_eq!(loaded.readability, Readability::Current);
        assert_eq!(loaded.sources, sources);
    }

    #[test]
    fn writing_is_deterministic() {
        let a = to_bytes(&doc(), &BTreeMap::new()).unwrap();
        let b = to_bytes(&doc(), &BTreeMap::new()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn saved_bytes_are_fixed_across_platforms() {
        let hash = blake3::hash(&to_bytes(&doc(), &BTreeMap::new()).unwrap())
            .to_hex()
            .to_string();
        assert_eq!(hash, EXPECTED_SAVE_HASH);
    }

    const EXPECTED_SAVE_HASH: &str =
        "4d127e5e83ae45589bfcf697643e23c860171590ba83a5b12fb40a495b9bd107";

    #[test]
    fn newer_format_opens_read_only_if_it_parses() {
        let newer = SAMPLE.replacen("format: 1", "format: 99", 1);
        let bytes = zip_with(&[("project.ron", &newer)]);
        let loaded = from_bytes(&bytes).unwrap();
        assert_eq!(loaded.readability, Readability::NewerReadOnly);
    }

    // Fields added within a format (`recipe`) don't stop an older version
    // opening the file.
    #[test]
    fn fields_it_doesnt_know_are_skipped() {
        let more = SAMPLE.replacen(
            "name: ",
            "later: Some((style: \"lace\", list: [(1, 2)])), name: ",
            1,
        );
        assert_ne!(more, SAMPLE);
        let loaded = from_bytes(&zip_with(&[("project.ron", &more)])).unwrap();
        let plain = from_bytes(&zip_with(&[("project.ron", SAMPLE)])).unwrap();
        assert_eq!(loaded.document, plain.document);
        assert_eq!(loaded.readability, Readability::Current);
    }

    #[test]
    fn newer_format_that_doesnt_parse_says_update() {
        let newer =
            SAMPLE
                .replacen("format: 1", "format: 99", 1)
                .replacen("ShadowBox", "Hologram", 1);
        let err = from_bytes(&zip_with(&[("project.ron", &newer)])).unwrap_err();
        assert!(
            matches!(err, ProjectFileError::TooNew { format: 99 }),
            "{err}"
        );
    }

    #[test]
    fn too_old_and_damaged_files_get_clear_errors() {
        let old = SAMPLE.replacen("format: 1", "format: 0", 1);
        assert!(matches!(
            from_bytes(&zip_with(&[("project.ron", &old)])),
            Err(ProjectFileError::TooOld { format: 0 })
        ));
        assert!(matches!(
            from_bytes(b"not a zip"),
            Err(ProjectFileError::Container(_))
        ));
        assert!(matches!(
            from_bytes(&zip_with(&[("other.txt", "x")])),
            Err(ProjectFileError::Missing("project.ron"))
        ));
    }

    #[test]
    fn earlier_designs_with_a_star_are_saved() {
        let mut doc = doc();
        let mut design = doc.project.design();
        design.recipe = Some(Arc::new(ll_model::recipe::Recipe::new(
            "lace",
            3,
            ll_model::units::Um::new_checked(200_000).unwrap(),
        )));
        design.made = Some(Arc::clone(&design.piece));
        doc.history.add(&design);
        let layers = &mut Arc::make_mut(&mut design.piece).layers;
        layers.pop();
        doc.history.star(&design, true);
        let loaded = from_bytes(&to_bytes(&doc, &BTreeMap::new()).unwrap()).unwrap();
        assert_eq!(loaded.document.history, doc.history.starred());
        assert_eq!(loaded.document.history.entries[0].design(), design);
        // As an LL Studio before this one wrote it, if it ever did.
        let old = "(format: 1, acks: {}, history: (entries: []))";
        let loaded =
            from_bytes(&zip_with(&[("project.ron", SAMPLE), ("history.ron", old)])).unwrap();
        assert!(loaded.document.history.entries.is_empty());
    }

    #[test]
    fn missing_history_is_fine() {
        let loaded = from_bytes(&zip_with(&[("project.ron", SAMPLE)])).unwrap();
        assert!(loaded.document.acks.is_empty());
    }

    fn zip_with(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            zip.start_file(*name, options()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
}
