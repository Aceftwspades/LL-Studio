//! Binary glTF 2.0 (GLB) for viewing a piece in 3D: Android's scene
//! viewer, web viewers, Blender (PLAN §9.1 outputs, M4).
//!
//! Flat colours per material (procedural grain can't be exported), walls
//! in their own material, positions in metres with y up and the front
//! toward +z, as glTF wants. One buffer, one mesh per distinct slab and
//! colouring, one node per placed part. Deterministic bytes.

use std::fmt::Write as _;

/// A material: a flat PBR colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// Its name.
    pub name: String,
    /// Base colour, linear RGBA.
    pub rgba: [f32; 4],
    /// Roughness, 0–1.
    pub roughness: f32,
}

/// A triangle mesh, metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// Its name.
    pub name: String,
    /// Positions.
    pub positions: Vec<[f32; 3]>,
    /// Unit normals, one per position.
    pub normals: Vec<[f32; 3]>,
    /// Primitives: triangle indices (counter-clockwise from outside) and
    /// the material each is drawn in.
    pub primitives: Vec<(Vec<u32>, usize)>,
}

/// A placed mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Its name.
    pub name: String,
    /// Index into the meshes.
    pub mesh: usize,
    /// Where it sits, metres.
    pub translation: [f32; 3],
}

/// Why a GLB can't be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GlbError {
    /// Nothing to write.
    #[error("nothing to write")]
    Empty,
    /// A mesh's normals don't match its positions, an index is out of
    /// range, or a node or primitive names a missing mesh or material.
    #[error("{0}")]
    Inconsistent(String),
    /// Over glTF's 4 GiB.
    #[error("too large for a GLB")]
    TooLarge,
}

/// Text safe in a JSON string.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A finite f32 as JSON (non-finite values become 0).
fn num(v: f32) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0".to_owned()
    }
}

fn vec3(v: [f32; 3]) -> String {
    format!("[{},{},{}]", num(v[0]), num(v[1]), num(v[2]))
}

/// The GLB bytes for `nodes` placing `meshes` drawn in `materials`.
///
/// # Errors
/// [`GlbError::Empty`] with no nodes, [`GlbError::Inconsistent`] for a bad
/// reference, [`GlbError::TooLarge`] past 4 GiB.
#[expect(clippy::too_many_lines, reason = "one document written in order")]
pub fn glb(meshes: &[Mesh], materials: &[Material], nodes: &[Node]) -> Result<Vec<u8>, GlbError> {
    if nodes.is_empty() {
        return Err(GlbError::Empty);
    }
    let bad = |s: String| GlbError::Inconsistent(s);
    for n in nodes {
        if n.mesh >= meshes.len() {
            return Err(bad(format!("node {:?} names mesh {}", n.name, n.mesh)));
        }
    }
    let mut bin: Vec<u8> = Vec::new();
    let mut views = String::new();
    let mut accessors = String::new();
    let (mut nv, mut na) = (0usize, 0usize);
    let mut mesh_json = Vec::with_capacity(meshes.len());
    let len32 = |n: usize| u32::try_from(n).map_err(|_| GlbError::TooLarge);
    for m in meshes {
        if m.normals.len() != m.positions.len() || m.positions.is_empty() {
            return Err(bad(format!(
                "mesh {:?} has {} normals for {} positions",
                m.name,
                m.normals.len(),
                m.positions.len()
            )));
        }
        let count = len32(m.positions.len())?;
        // Positions, then normals, each its own view.
        let mut attr = [0usize; 2];
        for (k, data) in [&m.positions, &m.normals].into_iter().enumerate() {
            let offset = bin.len();
            for v in data {
                for c in v {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let _ = write!(
                views,
                "{}{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{},\"target\":34962}}",
                if nv > 0 { "," } else { "" },
                bin.len() - offset
            );
            let minmax = if k == 0 {
                let mut lo = [f32::MAX; 3];
                let mut hi = [f32::MIN; 3];
                for v in data {
                    for a in 0..3 {
                        lo[a] = lo[a].min(v[a]);
                        hi[a] = hi[a].max(v[a]);
                    }
                }
                format!(",\"min\":{},\"max\":{}", vec3(lo), vec3(hi))
            } else {
                String::new()
            };
            let _ = write!(
                accessors,
                "{}{{\"bufferView\":{nv},\"componentType\":5126,\"count\":{count},\"type\":\"VEC3\"{minmax}}}",
                if na > 0 { "," } else { "" }
            );
            attr[k] = na;
            nv += 1;
            na += 1;
        }
        let mut prims = Vec::with_capacity(m.primitives.len());
        for (indices, material) in &m.primitives {
            if *material >= materials.len() {
                return Err(bad(format!("mesh {:?} names material {material}", m.name)));
            }
            if indices.is_empty() || !indices.len().is_multiple_of(3) {
                return Err(bad(format!(
                    "mesh {:?} has {} indices",
                    m.name,
                    indices.len()
                )));
            }
            if indices.iter().any(|&i| i >= count) {
                return Err(bad(format!(
                    "mesh {:?} has an index past its {count} positions",
                    m.name
                )));
            }
            let offset = bin.len();
            for i in indices {
                bin.extend_from_slice(&i.to_le_bytes());
            }
            let _ = write!(
                views,
                ",{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{},\"target\":34963}}",
                bin.len() - offset
            );
            let _ = write!(
                accessors,
                ",{{\"bufferView\":{nv},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
                indices.len()
            );
            prims.push(format!(
                "{{\"attributes\":{{\"POSITION\":{},\"NORMAL\":{}}},\"indices\":{na},\"material\":{material},\"mode\":4}}",
                attr[0], attr[1]
            ));
            nv += 1;
            na += 1;
        }
        mesh_json.push(format!(
            "{{\"name\":{},\"primitives\":[{}]}}",
            json_str(&m.name),
            prims.join(",")
        ));
    }
    let mats: Vec<String> = materials
        .iter()
        .map(|m| {
            format!(
                "{{\"name\":{},\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},{}],\"metallicFactor\":0,\"roughnessFactor\":{}}}}}",
                json_str(&m.name),
                num(m.rgba[0].clamp(0.0, 1.0)),
                num(m.rgba[1].clamp(0.0, 1.0)),
                num(m.rgba[2].clamp(0.0, 1.0)),
                num(m.rgba[3].clamp(0.0, 1.0)),
                num(m.roughness.clamp(0.0, 1.0))
            )
        })
        .collect();
    let node_json: Vec<String> = nodes
        .iter()
        .map(|n| {
            format!(
                "{{\"name\":{},\"mesh\":{},\"translation\":{}}}",
                json_str(&n.name),
                n.mesh,
                vec3(n.translation)
            )
        })
        .collect();
    let roots: Vec<String> = (0..nodes.len()).map(|i| i.to_string()).collect();
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"LL Studio\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"buffers\":[{{\"byteLength\":{}}}],\"bufferViews\":[{views}],\"accessors\":[{accessors}]}}",
        roots.join(","),
        node_json.join(","),
        mesh_json.join(","),
        mats.join(","),
        bin.len()
    );
    // Chunks padded to 4 bytes: JSON with spaces, BIN with zeros.
    let mut json = json.into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = len32(12 + 8 + json.len() + 8 + bin.len())?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&len32(json.len())?.to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&len32(bin.len())?.to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri() -> Mesh {
        Mesh {
            name: "tri \"one\"".to_owned(),
            positions: vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.003]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            primitives: vec![(vec![0, 1, 2], 0), (vec![0, 2, 1], 1)],
        }
    }

    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
    }

    #[test]
    fn a_glb_has_its_header_chunks_and_consistent_buffer() {
        let mats = vec![
            Material {
                name: "wood".to_owned(),
                rgba: [0.6, 0.4, 0.2, 1.0],
                roughness: 0.8,
            },
            Material {
                name: "char".to_owned(),
                rgba: [0.05, 0.03, 0.02, 1.0],
                roughness: 0.9,
            },
        ];
        let nodes = vec![
            Node {
                name: "L1".to_owned(),
                mesh: 0,
                translation: [0.0, 0.0, 0.0],
            },
            Node {
                name: "L2".to_owned(),
                mesh: 0,
                translation: [0.0, 0.0, 0.009],
            },
        ];
        let b = glb(&[tri()], &mats, &nodes).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(&b[..4], b"glTF");
        assert_eq!(u32_at(&b, 4), 2);
        assert_eq!(u32_at(&b, 8) as usize, b.len());
        let jl = u32_at(&b, 12) as usize;
        assert_eq!(&b[16..20], b"JSON");
        assert_eq!(jl % 4, 0);
        let json = std::str::from_utf8(&b[20..20 + jl]).unwrap_or_default();
        let bl = u32_at(&b, 20 + jl) as usize;
        assert_eq!(&b[24 + jl..28 + jl], b"BIN\0");
        assert_eq!(28 + jl + bl, b.len());
        // 3 positions + 3 normals (36 bytes each) + 2 × 3 indices (12 each).
        assert!(json.contains("\"buffers\":[{\"byteLength\":96}]"), "{json}");
        assert!(json.contains("\"min\":[0,0,0],\"max\":[0.1,0.1,0.003]"));
        assert!(json.contains("\"name\":\"tri \\\"one\\\"\""));
        assert!(json.contains("\"translation\":[0,0,0.009]"));
        assert!(json.contains("\"material\":1"));
        assert!(json.contains("\"baseColorFactor\":[0.6,0.4,0.2,1]"));
        // The second primitive's indices sit last in the buffer.
        let bin = &b[28 + jl..];
        assert_eq!(
            [u32_at(bin, 84), u32_at(bin, 88), u32_at(bin, 92)],
            [0, 2, 1]
        );
        assert_eq!(glb(&[tri()], &mats, &nodes).ok(), Some(b), "deterministic");
    }

    #[test]
    fn bad_references_are_refused() {
        let m = Material {
            name: "m".to_owned(),
            rgba: [1.0; 4],
            roughness: 0.5,
        };
        let node = |mesh| Node {
            name: "n".to_owned(),
            mesh,
            translation: [0.0; 3],
        };
        assert_eq!(
            glb(&[tri()], std::slice::from_ref(&m), &[]),
            Err(GlbError::Empty)
        );
        assert!(glb(&[tri()], &[m.clone(), m.clone()], &[node(1)]).is_err());
        assert!(
            glb(&[tri()], std::slice::from_ref(&m), &[node(0)]).is_err(),
            "material 1 is missing"
        );
        let mut far = tri();
        far.primitives = vec![(vec![0, 1, 3], 0)];
        assert!(glb(&[far], &[m], &[node(0)]).is_err());
    }
}
