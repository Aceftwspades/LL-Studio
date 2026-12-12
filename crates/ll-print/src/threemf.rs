//! Generic 3MF (3MF core specification 1.3).
//!
//! One `3D/3dmodel.model` holds every part as its own named object with a
//! base material (a filament's name and colour) and a build item placing it.
//! Bambu Studio opens this as geometry: colours may be ignored and filaments
//! are mapped by hand (PLAN §9.2 Exports 2); the Bambu project 3MF is a
//! separate writer.
//!
//! The bytes are deterministic: positions are written as exact decimals
//! from µm, materials in first-use order, and the zip carries fixed times.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use ll_mesh::solid::Solid;
use zip::write::SimpleFileOptions;

/// One printed part.
#[derive(Clone, Debug)]
pub struct Part<'a> {
    /// The object's name, as the slicer lists it (e.g. `L3_comb_NE`).
    pub name: String,
    /// Its mesh, µm.
    pub solid: &'a Solid,
    /// The filament's name (e.g. `PLA Basic Black`).
    pub material: String,
    /// The filament's colour, RGBA.
    pub colour: [u8; 4],
    /// Where the part sits on the plate: a translation, µm.
    pub at: [i32; 3],
}

/// Why a 3MF can't be written.
#[derive(Debug, thiserror::Error)]
pub enum ThreeMfError {
    /// Nothing to write.
    #[error("no parts to write")]
    Empty,
    /// A part's mesh isn't closed: 3MF objects must be solids.
    #[error("part {0:?} is not a closed solid")]
    Open(String),
    /// A part has too many vertices for 3MF's indices.
    #[error("part {0:?} is too large")]
    TooLarge(String),
    /// The zip couldn't be written.
    #[error("writing the 3MF package: {0}")]
    Zip(String),
}

pub(crate) const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

pub(crate) const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

/// Parts as generic 3MF bytes.
///
/// # Errors
/// [`ThreeMfError::Empty`] with no parts, [`ThreeMfError::Open`] for a part
/// whose mesh isn't watertight, [`ThreeMfError::TooLarge`] past `u32`
/// indices, [`ThreeMfError::Zip`] if packaging fails.
pub fn three_mf(parts: &[Part<'_>]) -> Result<Vec<u8>, ThreeMfError> {
    package(parts, None)
}

/// Parts as one object named `name`, each a component of it placed at its
/// own `at` (a slicer keeps them where they are relative to each other, as
/// parts of one model it can give each a filament: a colour relief's
/// bands, stacked).
///
/// # Errors
/// As [`three_mf`].
pub fn three_mf_assembly(name: &str, parts: &[Part<'_>]) -> Result<Vec<u8>, ThreeMfError> {
    package(parts, Some(name))
}

fn package(parts: &[Part<'_>], assembly: Option<&str>) -> Result<Vec<u8>, ThreeMfError> {
    if parts.is_empty() {
        return Err(ThreeMfError::Empty);
    }
    let model = model(parts, assembly)?;
    let zerr = |e: &dyn std::fmt::Display| ThreeMfError::Zip(e.to_string());
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("3D/3dmodel.model", model.as_str()),
    ] {
        zip.start_file(name, options()).map_err(|e| zerr(&e))?;
        zip.write_all(body.as_bytes()).map_err(|e| zerr(&e))?;
    }
    Ok(zip.finish().map_err(|e| zerr(&e))?.into_inner())
}

/// Files as a zip archive, the same bytes every time (no dates), for
/// other programs' packages (wled-effects-studio's project zip).
///
/// # Errors
/// If packaging fails.
pub fn zip_files(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, options())
            .map_err(|e| e.to_string())?;
        zip.write_all(body).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644)
        .system(zip::System::Unix)
}

/// The model part's XML: each part its own build item, or with an
/// `assembly` name, all of them components of one object.
fn model(parts: &[Part<'_>], assembly: Option<&str>) -> Result<String, ThreeMfError> {
    // Materials in first-use order.
    let mut materials: Vec<(&str, [u8; 4])> = Vec::new();
    let index: Vec<usize> = parts
        .iter()
        .map(|p| {
            let key = (p.material.as_str(), p.colour);
            materials.iter().position(|m| *m == key).unwrap_or_else(|| {
                materials.push(key);
                materials.len() - 1
            })
        })
        .collect();
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str(
        "<model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
    );
    s.push_str(" <metadata name=\"Application\">LL Studio</metadata>\n");
    s.push_str(" <resources>\n  <basematerials id=\"1\">\n");
    for (name, c) in &materials {
        let _ = writeln!(
            s,
            "   <base name=\"{}\" displaycolor=\"#{:02X}{:02X}{:02X}{:02X}\"/>",
            escape(name),
            c[0],
            c[1],
            c[2],
            c[3]
        );
    }
    s.push_str("  </basematerials>\n");
    for (k, (p, m)) in parts.iter().zip(&index).enumerate() {
        if !p.solid.is_watertight() || p.solid.triangles.is_empty() {
            return Err(ThreeMfError::Open(p.name.clone()));
        }
        if u32::try_from(p.solid.vertices.len()).is_err() {
            return Err(ThreeMfError::TooLarge(p.name.clone()));
        }
        let _ = writeln!(
            s,
            "  <object id=\"{}\" type=\"model\" name=\"{}\" pid=\"1\" pindex=\"{m}\">\n   <mesh>\n    <vertices>",
            k + 2,
            escape(&p.name)
        );
        for v in &p.solid.vertices {
            let _ = writeln!(
                s,
                "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                dec(v[0]),
                dec(v[1]),
                dec(v[2])
            );
        }
        s.push_str("    </vertices>\n    <triangles>\n");
        for t in &p.solid.triangles {
            let _ = writeln!(
                s,
                "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        s.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    if let Some(name) = assembly {
        let id = parts.len() + 2;
        let _ = writeln!(
            s,
            "  <object id=\"{id}\" type=\"model\" name=\"{}\">\n   <components>",
            escape(name)
        );
        for (k, p) in parts.iter().enumerate() {
            let _ = writeln!(
                s,
                "    <component objectid=\"{}\" transform=\"1 0 0 0 1 0 0 0 1 {} {} {}\"/>",
                k + 2,
                dec(p.at[0]),
                dec(p.at[1]),
                dec(p.at[2])
            );
        }
        s.push_str("   </components>\n  </object>\n");
        s.push_str(" </resources>\n <build>\n");
        let _ = writeln!(s, "  <item objectid=\"{id}\"/>");
        s.push_str(" </build>\n</model>\n");
        return Ok(s);
    }
    s.push_str(" </resources>\n <build>\n");
    for (k, p) in parts.iter().enumerate() {
        let _ = writeln!(
            s,
            "  <item objectid=\"{}\" transform=\"1 0 0 0 1 0 0 0 1 {} {} {}\"/>",
            k + 2,
            dec(p.at[0]),
            dec(p.at[1]),
            dec(p.at[2])
        );
    }
    s.push_str(" </build>\n</model>\n");
    Ok(s)
}

/// µm as an exact decimal of mm, without trailing zeros (`-1500` → `-1.5`).
fn dec(um: i32) -> String {
    let sign = if um < 0 { "-" } else { "" };
    let a = um.unsigned_abs();
    let (whole, frac) = (a / 1000, a % 1000);
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let f = format!("{frac:03}");
        format!("{sign}{whole}.{}", f.trim_end_matches('0'))
    }
}

/// Text safe inside an XML attribute or element.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than tab/newline aren't allowed in XML 1.0.
            c if c.is_control() && c != '\t' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;
    use ll_mesh::solid::{SlabSpec, slab_stack};
    use std::io::Read as _;

    fn square(x: i32, y: i32, s: i32) -> Vec<Point> {
        [(x, y), (x + s, y), (x + s, y + s), (x, y + s)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec()
    }

    fn block(s: i32, h: i32) -> Solid {
        slab_stack(&[SlabSpec {
            shapes: vec![vec![square(0, 0, s)]],
            z0: 0,
            z1: h,
        }])
        .unwrap_or_else(|e| unreachable!("{e}"))
    }

    fn unzip(bytes: &[u8]) -> Vec<(String, String)> {
        let mut a =
            zip::ZipArchive::new(Cursor::new(bytes)).unwrap_or_else(|e| unreachable!("{e}"));
        (0..a.len())
            .map(|i| {
                let mut f = a.by_index(i).unwrap_or_else(|e| unreachable!("{e}"));
                let mut s = String::new();
                f.read_to_string(&mut s)
                    .unwrap_or_else(|e| unreachable!("{e}"));
                let name = f
                    .name()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default();
                (name, s)
            })
            .collect()
    }

    /// Every `name="value"` of `attr` in `xml`, in order.
    fn attrs<'a>(xml: &'a str, attr: &str) -> Vec<&'a str> {
        let key = format!(" {attr}=\"");
        xml.match_indices(&key)
            .map(|(i, _)| {
                let rest = &xml[i + key.len()..];
                &rest[..rest.find('"').unwrap_or(0)]
            })
            .collect()
    }

    #[test]
    fn an_assembly_is_one_object_of_stacked_parts() {
        let (a, b) = (block(10_000, 3_000), block(10_000, 3_000));
        let part = |name: &str, solid, z| Part {
            name: name.to_owned(),
            solid,
            material: "PLA".to_owned(),
            colour: [0, 0, 0, 255],
            at: [1_000, 2_000, z],
        };
        let bytes = three_mf_assembly("relief", &[part("L1", &a, 0), part("L2", &b, 0)])
            .unwrap_or_else(|e| unreachable!("{e}"));
        let files = unzip(&bytes);
        let model = &files
            .iter()
            .find(|(n, _)| n == "3D/3dmodel.model")
            .unwrap_or_else(|| unreachable!())
            .1;
        // Two meshes, one object of two components, one build item.
        assert_eq!(model.matches("<mesh>").count(), 2);
        assert_eq!(model.matches("<component ").count(), 2);
        assert_eq!(attrs(model, "objectid"), ["2", "3", "4"]);
        assert!(model.contains("name=\"relief\""));
        assert!(model.contains("transform=\"1 0 0 0 1 0 0 0 1 1 2 0\""));
    }

    #[test]
    fn decimals_are_exact_millimetres() {
        assert_eq!(dec(0), "0");
        assert_eq!(dec(1500), "1.5");
        assert_eq!(dec(-1500), "-1.5");
        assert_eq!(dec(3), "0.003");
        assert_eq!(dec(-20), "-0.02");
        assert_eq!(dec(i32::MIN), "-2147483.648");
        assert_eq!(escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
    }

    #[test]
    fn parts_become_named_coloured_objects_placed_on_the_plate() {
        let (a, b) = (block(10_000, 3_000), block(4_000, 2_500));
        let black = [0, 0, 0, 255];
        let part = |name: &str, solid, material: &str, colour, at| Part {
            name: name.to_owned(),
            solid,
            material: material.to_owned(),
            colour,
            at,
        };
        let parts = [
            part(
                "L1_comb_N",
                &a,
                "PLA Basic Black",
                black,
                [20_000, 30_000, 0],
            ),
            part(
                "clip <&>",
                &b,
                "PETG HF White",
                [255, 255, 255, 255],
                [0, 0, 0],
            ),
            part("L1_comb_S", &a, "PLA Basic Black", black, [-1_500, 0, 0]),
        ];
        let bytes = three_mf(&parts).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(three_mf(&parts).ok(), Some(bytes.clone()), "deterministic");
        let files = unzip(&bytes);
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(
            names,
            ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"]
        );
        let xml = &files[2].1;
        // Two materials, shared by the two black combs.
        assert_eq!(attrs(xml, "displaycolor"), ["#000000FF", "#FFFFFFFF"]);
        assert_eq!(attrs(xml, "pindex"), ["0", "1", "0"]);
        assert_eq!(
            attrs(xml, "name")[3..],
            ["L1_comb_N", "clip &lt;&amp;&gt;", "L1_comb_S"]
        );
        assert_eq!(
            attrs(xml, "transform"),
            [
                "1 0 0 0 1 0 0 0 1 20 30 0",
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 -1.5 0 0"
            ]
        );
        // Each object's triangles index its own vertices, and the
        // coordinates are the solid's, in mm.
        for (k, obj) in xml.split("<object ").skip(1).enumerate() {
            let solid = parts[k].solid;
            let xs = attrs(obj, "x");
            assert_eq!(xs.len(), solid.vertices.len());
            let v1 = attrs(obj, "v1");
            assert_eq!(v1.len(), solid.triangles.len());
            for (x, v) in xs.iter().zip(&solid.vertices) {
                assert_eq!(*x, dec(v[0]));
            }
            for t in v1.iter().chain(&attrs(obj, "v2")).chain(&attrs(obj, "v3")) {
                let i: usize = t.parse().unwrap_or(usize::MAX);
                assert!(i < solid.vertices.len());
            }
        }
    }

    #[test]
    fn open_meshes_and_empty_lists_are_refused() {
        assert!(matches!(three_mf(&[]), Err(ThreeMfError::Empty)));
        let mut open = block(5_000, 1_000);
        open.triangles.pop();
        let p = Part {
            name: "torn".to_owned(),
            solid: &open,
            material: "PLA".to_owned(),
            colour: [1, 2, 3, 4],
            at: [0; 3],
        };
        assert!(matches!(three_mf(&[p]), Err(ThreeMfError::Open(n)) if n == "torn"));
    }
}
