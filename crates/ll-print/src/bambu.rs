//! Bambu project 3MF (PLAN §9.2 Exports 1), made from one of our own
//! generic 3MF files ([`crate::threemf`]): the same meshes and places,
//! laid out as Bambu Studio lays out a project, so it opens with each part
//! a named object on plate 1 and assigned to its own filament slot.
//!
//! The layout is the one an X2D project saved by Bambu Studio 02.09.01.70
//! has (PLAN §9.2, "Bambu project 3MF, as Bambu Studio writes it"):
//!
//! - `3D/3dmodel.model` in Bambu Studio's namespace: each mesh is an
//!   object, held by a second object as its one `<component>`, and the
//!   build places the holders.
//! - `Metadata/model_settings.config`: each holder's name and filament
//!   (`extruder`, 1-based in the order the generic file lists its
//!   materials), its part, and plate 1 listing every holder.
//! - `Metadata/slice_info.config`: the Bambu Studio version it's laid out
//!   for.
//!
//! Bambu Studio reads `model_settings.config` only from files whose
//! `Application` metadata names Bambu Studio, so the model says
//! `BambuStudio-02.09.01.70` (with LL Studio as `Generator`). There is no
//! `project_settings.config`: printer, print and filament presets stay the
//! ones the owner has selected, which are their own system presets. Until
//! the owner has opened one of these in Bambu Studio, treat the format as
//! unconfirmed [V].

use std::fmt::Write as _;
use std::io::{Cursor, Read as _, Write as _};

use zip::write::SimpleFileOptions;

/// The Bambu Studio version the layout follows.
pub const STUDIO_VERSION: &str = "02.09.01.70";

/// A filament slot of a Bambu project: the generic file's material.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    /// The material's name, as the generic file has it.
    pub name: String,
    /// Its colour, `#RRGGBBAA`.
    pub colour: String,
}

/// One object read back from our generic model.
struct Object {
    id: u32,
    name: String,
    slot: usize,
    mesh: String,
}

/// `generic` (bytes from [`crate::threemf::three_mf`]) as a Bambu
/// project, and its filament slots in order (slot 1 first).
///
/// # Errors
/// When `generic` isn't one of our own generic 3MF files.
pub fn project(generic: &[u8]) -> Result<(Vec<u8>, Vec<Slot>), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(generic)).map_err(|e| e.to_string())?;
    let mut xml = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .map_err(|e| e.to_string())?
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    let (slots, objects, items) = read(&xml)?;
    let model = model(&objects, &items);
    let settings = model_settings(&objects);
    let info = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n  <header>\n    <header_item key=\"X-BBL-Client-Type\" value=\"slicer\"/>\n    <header_item key=\"X-BBL-Client-Version\" value=\"{STUDIO_VERSION}\"/>\n  </header>\n</config>\n"
    );
    let zerr = |e: &dyn std::fmt::Display| e.to_string();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644)
        .system(zip::System::Unix);
    for (name, body) in [
        ("[Content_Types].xml", crate::threemf::CONTENT_TYPES),
        ("_rels/.rels", crate::threemf::RELS),
        ("3D/3dmodel.model", model.as_str()),
        ("Metadata/model_settings.config", settings.as_str()),
        ("Metadata/slice_info.config", info.as_str()),
    ] {
        zip.start_file(name, options).map_err(|e| zerr(&e))?;
        zip.write_all(body.as_bytes()).map_err(|e| zerr(&e))?;
    }
    let bytes = zip.finish().map_err(|e| zerr(&e))?.into_inner();
    Ok((bytes, slots))
}

/// The value of `attr` in the tag `line`.
fn attr<'a>(line: &'a str, attr: &str) -> Option<&'a str> {
    let key = format!(" {attr}=\"");
    let i = line.find(&key)? + key.len();
    let rest = &line[i..];
    Some(&rest[..rest.find('"')?])
}

/// Build items: (object id, transform).
type Items = Vec<(u32, String)>;

/// Our generic model's materials, objects and build items.
fn read(xml: &str) -> Result<(Vec<Slot>, Vec<Object>, Items), String> {
    let bad = |what: &str| format!("not an LL Studio 3MF: {what}");
    let mut slots = Vec::new();
    let mut objects: Vec<Object> = Vec::new();
    let mut items = Vec::new();
    let mut open: Option<Object> = None;
    for line in xml.lines() {
        let t = line.trim_start();
        if let Some(o) = open.as_mut() {
            if t.starts_with("</object>") {
                objects.extend(open.take());
            } else {
                o.mesh.push_str(line);
                o.mesh.push('\n');
            }
        } else if t.starts_with("<base ") {
            slots.push(Slot {
                name: attr(t, "name")
                    .ok_or_else(|| bad("a material without a name"))?
                    .to_owned(),
                colour: attr(t, "displaycolor")
                    .ok_or_else(|| bad("a material without a colour"))?
                    .to_owned(),
            });
        } else if t.starts_with("<object ") {
            let num = |k: &str| {
                attr(t, k)
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or_else(|| bad("an object without its id or material"))
            };
            open = Some(Object {
                id: num("id")?,
                name: attr(t, "name").unwrap_or_default().to_owned(),
                slot: usize::try_from(num("pindex")?).map_err(|e| e.to_string())?,
                mesh: String::new(),
            });
        } else if t.starts_with("<item ") {
            let id = attr(t, "objectid")
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or_else(|| bad("a build item without an object"))?;
            let tr = attr(t, "transform").ok_or_else(|| bad("a build item without a place"))?;
            items.push((id, tr.to_owned()));
        }
    }
    if objects.is_empty() || open.is_some() {
        return Err(bad("no whole objects"));
    }
    if objects.iter().any(|o| o.slot >= slots.len()) {
        return Err(bad("an object's material is missing"));
    }
    Ok((slots, objects, items))
}

/// The holder object's id for mesh object `id`.
fn holder(objects: &[Object], id: u32) -> u32 {
    let top = objects.iter().map(|o| o.id).max().unwrap_or(0);
    top + id
}

/// The Bambu-laid-out model.
fn model(objects: &[Object], items: &[(u32, String)]) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str(
        "<model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" \
         xmlns:BambuStudio=\"http://schemas.bambulab.com/package/2021\">\n",
    );
    let _ = writeln!(
        s,
        " <metadata name=\"Application\">BambuStudio-{STUDIO_VERSION}</metadata>"
    );
    s.push_str(" <metadata name=\"BambuStudio:3mfVersion\">1</metadata>\n");
    s.push_str(" <metadata name=\"Generator\">LL Studio</metadata>\n");
    s.push_str(" <resources>\n");
    for o in objects {
        let _ = writeln!(s, "  <object id=\"{}\" type=\"model\">", o.id);
        s.push_str(&o.mesh);
        s.push_str("  </object>\n");
    }
    for o in objects {
        let _ = writeln!(
            s,
            "  <object id=\"{}\" type=\"model\">\n   <components>\n    <component objectid=\"{}\" transform=\"1 0 0 0 1 0 0 0 1 0 0 0\"/>\n   </components>\n  </object>",
            holder(objects, o.id),
            o.id
        );
    }
    s.push_str(" </resources>\n <build>\n");
    for (id, tr) in items {
        let _ = writeln!(
            s,
            "  <item objectid=\"{}\" transform=\"{tr}\" printable=\"1\"/>",
            holder(objects, *id)
        );
    }
    s.push_str(" </build>\n</model>\n");
    s
}

/// `Metadata/model_settings.config`: each holder's name and filament, its
/// part, and plate 1.
fn model_settings(objects: &[Object]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n");
    for o in objects {
        // Names were escaped once already, in the generic model.
        let _ = writeln!(
            s,
            "  <object id=\"{}\">\n    <metadata key=\"name\" value=\"{name}\"/>\n    <metadata key=\"extruder\" value=\"{}\"/>\n    <part id=\"{}\" subtype=\"normal_part\">\n      <metadata key=\"name\" value=\"{name}\"/>\n      <metadata key=\"matrix\" value=\"1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1\"/>\n    </part>\n  </object>",
            holder(objects, o.id),
            o.slot + 1,
            o.id,
            name = o.name
        );
    }
    s.push_str("  <plate>\n    <metadata key=\"plater_id\" value=\"1\"/>\n    <metadata key=\"plater_name\" value=\"\"/>\n    <metadata key=\"locked\" value=\"false\"/>\n");
    for (k, o) in objects.iter().enumerate() {
        let _ = writeln!(
            s,
            "    <model_instance>\n      <metadata key=\"object_id\" value=\"{}\"/>\n      <metadata key=\"instance_id\" value=\"0\"/>\n      <metadata key=\"identify_id\" value=\"{}\"/>\n    </model_instance>",
            holder(objects, o.id),
            k + 1
        );
    }
    s.push_str("  </plate>\n</config>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::threemf::{Part, three_mf};
    use ll_core::geom::Point;
    use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

    fn block(s: i32, h: i32) -> Solid {
        slab_stack(&[SlabSpec {
            shapes: vec![vec![vec![
                Point::new(0, 0),
                Point::new(s, 0),
                Point::new(s, s),
                Point::new(0, s),
            ]]],
            z0: 0,
            z1: h,
        }])
        .unwrap_or_else(|e| unreachable!("{e}"))
    }

    fn files(bytes: &[u8]) -> Vec<(String, String)> {
        let mut a = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        (0..a.len())
            .map(|i| {
                let mut f = a.by_index(i).unwrap();
                let mut s = String::new();
                f.read_to_string(&mut s).unwrap();
                (
                    f.name()
                        .map(std::borrow::Cow::into_owned)
                        .unwrap_or_default(),
                    s,
                )
            })
            .collect()
    }

    #[test]
    fn a_generic_file_becomes_a_bambu_project_with_a_slot_per_material() {
        let (a, b) = (block(10_000, 3_000), block(4_000, 2_500));
        let part = |name: &str, solid, material: &str, colour, at| Part {
            name: name.to_owned(),
            solid,
            material: material.to_owned(),
            colour,
            at,
        };
        let black = [0, 0, 0, 255];
        let generic = three_mf(&[
            part(
                "comb_NE",
                &a,
                "Bambu PLA Basic Black",
                black,
                [20_000, 30_000, 0],
            ),
            part("key <&>", &b, "Bambu PETG HF Black", black, [0, 0, 0]),
            part(
                "comb_SW",
                &a,
                "Bambu PLA Basic Black",
                black,
                [-1_500, 0, 0],
            ),
        ])
        .unwrap();
        let (bytes, slots) = project(&generic).unwrap();
        assert_eq!(project(&generic).unwrap().0, bytes, "deterministic");
        assert_eq!(
            slots,
            [
                Slot {
                    name: "Bambu PLA Basic Black".to_owned(),
                    colour: "#000000FF".to_owned()
                },
                Slot {
                    name: "Bambu PETG HF Black".to_owned(),
                    colour: "#000000FF".to_owned()
                }
            ]
        );
        let f = files(&bytes);
        let names: Vec<&str> = f.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "3D/3dmodel.model",
                "Metadata/model_settings.config",
                "Metadata/slice_info.config"
            ]
        );
        let (model, settings, info) = (&f[2].1, &f[3].1, &f[4].1);
        assert!(
            model.contains("<metadata name=\"Application\">BambuStudio-02.09.01.70</metadata>")
        );
        assert!(model.contains("xmlns:BambuStudio=\"http://schemas.bambulab.com/package/2021\""));
        assert!(!model.contains("basematerials") && !model.contains("pindex"));
        // Meshes 2–4, held by 6–8; the build places the holders where the
        // generic file placed the meshes.
        for (mesh, held) in [(2, 6), (3, 7), (4, 8)] {
            assert!(model.contains(&format!(
                "<object id=\"{held}\" type=\"model\">\n   <components>\n    <component objectid=\"{mesh}\""
            )));
        }
        assert!(model.contains(
            "<item objectid=\"6\" transform=\"1 0 0 0 1 0 0 0 1 20 30 0\" printable=\"1\"/>"
        ));
        assert!(model.contains(
            "<item objectid=\"8\" transform=\"1 0 0 0 1 0 0 0 1 -1.5 0 0\" printable=\"1\"/>"
        ));
        // The meshes are carried over whole.
        let generic_xml = &files(&generic)[2].1;
        let count = |x: &str, s: &str| x.matches(s).count();
        for tag in ["<vertex ", "<triangle "] {
            assert_eq!(count(model, tag), count(generic_xml, tag), "{tag}");
        }
        // Each holder's name and filament slot, and plate 1 with all three.
        assert!(settings.contains("<object id=\"6\">\n    <metadata key=\"name\" value=\"comb_NE\"/>\n    <metadata key=\"extruder\" value=\"1\"/>"));
        assert!(settings.contains("<object id=\"7\">\n    <metadata key=\"name\" value=\"key &lt;&amp;&gt;\"/>\n    <metadata key=\"extruder\" value=\"2\"/>"));
        assert!(settings.contains("<metadata key=\"extruder\" value=\"1\"/>\n    <part id=\"4\""));
        assert_eq!(count(settings, "<model_instance>"), 3);
        assert!(settings.contains("<metadata key=\"plater_id\" value=\"1\"/>"));
        assert!(info.contains("value=\"02.09.01.70\""));
        // Not one of ours: refused.
        assert!(project(b"not a zip").is_err());
    }
}
