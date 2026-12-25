//! What Windows shows the app by in Explorer, on the taskbar and in the task
//! manager: its icon, its name and its version, as a resource file that's
//! linked into the exe. The linker takes such a file as it is, and its layout
//! is plain, so it's written here rather than with the Windows SDK's tools.
//! `src/app_icon.rs` tests it on every system.
#![expect(
    clippy::disallowed_methods,
    reason = "build scripts read files and the environment"
)]

/// English (United States), as nearly every program's resources are.
const LANGUAGE: u16 = 0x0409;
/// The kinds of resource used: a picture, the list of them, the version.
const ICON: u16 = 3;
const ICONS: u16 = 14;
const VERSION: u16 = 16;

fn main() -> Result<(), String> {
    const ICO: &str = "assets/icon/ll-studio.ico";
    println!("cargo:rerun-if-changed={ICO}");
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    let ico = std::fs::read(ICO).map_err(|e| format!("reading {ICO}: {e}"))?;
    // Every such file starts with an empty entry.
    let mut out = vec![0; 32];
    out[4] = 32;
    for at in [8, 9, 12, 13] {
        out[at] = 0xFF;
    }
    pictures(&mut out, &ico).ok_or_else(|| format!("{ICO} isn't an icon"))?;
    let part = |name: &str| {
        env(&format!("CARGO_PKG_VERSION_{name}"))
            .parse()
            .unwrap_or(0)
    };
    let info = version(
        &env("CARGO_PKG_VERSION"),
        [part("MAJOR"), part("MINOR"), part("PATCH"), 0],
    );
    entry(
        &mut out,
        VERSION,
        1,
        &info.ok_or("the version is too long")?,
    )
    .ok_or("too long")?;
    let path = std::path::Path::new(&env("OUT_DIR")).join("ll-studio.res");
    std::fs::write(&path, out).map_err(|e| format!("writing {}: {e}", path.display()))?;
    if env("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins={}", path.display());
    }
    Ok(())
}

/// Adds a resource; they start at multiples of four.
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) -> Option<()> {
    out.extend(u32::try_from(data.len()).ok()?.to_le_bytes());
    out.extend(32_u32.to_le_bytes());
    for number in [kind, id] {
        out.extend([0xFF, 0xFF]);
        out.extend(number.to_le_bytes());
    }
    // Nothing for the data's version, then "may be moved, never written to".
    out.extend([0; 4]);
    out.extend(0x1030_u16.to_le_bytes());
    out.extend(LANGUAGE.to_le_bytes());
    out.extend([0; 8]);
    out.extend(data);
    pad(out);
    Some(())
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

/// The pictures of a .ico, then the list of them. The list is the file's own,
/// but for each picture's place in it: here that's the picture's number.
fn pictures(out: &mut Vec<u8>, ico: &[u8]) -> Option<()> {
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?);
    let mut list = ico.get(..6)?.to_vec();
    for id in 1..=count {
        let line = ico.get(6 + 16 * (usize::from(id) - 1)..)?.get(..16)?;
        let number = |at: usize| {
            let bytes = line.get(at..at + 4)?.try_into().ok()?;
            usize::try_from(u32::from_le_bytes(bytes)).ok()
        };
        entry(out, ICON, id, ico.get(number(12)?..)?.get(..number(8)?)?)?;
        list.extend(&line[..12]);
        list.extend(id.to_le_bytes());
    }
    entry(out, ICONS, 1, &list)
}

/// The version block: numbers for programs, then words for people. Windows
/// calls a program by its `FileDescription`.
fn version(words: &str, [major, minor, patch, build]: [u16; 4]) -> Option<Vec<u8>> {
    let mut fixed = Vec::new();
    let pair = |high: u16, low: u16| u32::from(high) << 16 | u32::from(low);
    let (high, low) = (pair(major, minor), pair(patch, build));
    for number in [
        0xFEEF_04BD, // what this is
        0x0001_0000, // and its version
        high,        // the file's version,
        low,
        high, // the product's
        low,
        0x3F, // which flags count, and none is set
        0,
        0x0004_0004, // for 32 and 64 bit Windows
        1,           // an app
        0,
        0, // no date
        0,
    ] {
        fixed.extend(number.to_le_bytes());
    }
    let said = [
        ("FileDescription", "LL Studio"),
        ("FileVersion", words),
        ("InternalName", "ll-studio"),
        ("OriginalFilename", "ll-studio.exe"),
        ("ProductName", "LL Studio"),
        ("ProductVersion", words),
    ];
    let said: Option<Vec<_>> = said
        .iter()
        .map(|(key, value)| block(key, Value::Text(value), &[]))
        .collect();
    // Its language, and that it's written in UTF-16.
    let table = block("040904B0", Value::Text(""), &said?)?;
    let mut which = LANGUAGE.to_le_bytes().to_vec();
    which.extend(0x04B0_u16.to_le_bytes());
    let which = block("Translation", Value::Bytes(&which), &[])?;
    block(
        "VS_VERSION_INFO",
        Value::Bytes(&fixed),
        &[
            block("StringFileInfo", Value::Text(""), &[table])?,
            block("VarFileInfo", Value::Text(""), &[which])?,
        ],
    )
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// A part of the version block: its length, its value's, whether that's text,
/// its key, its value and the parts inside it, each at a multiple of four.
fn block(key: &str, value: Value<'_>, inside: &[Vec<u8>]) -> Option<Vec<u8>> {
    let wide = |words: &str| -> Vec<u8> {
        let ended = words.encode_utf16().chain([0]);
        ended.flat_map(u16::to_le_bytes).collect()
    };
    // A text's length counts characters.
    let (text, len, value) = match value {
        Value::Text("") => (1_u16, 0, Vec::new()),
        Value::Text(words) => (1, wide(words).len() / 2, wide(words)),
        Value::Bytes(bytes) => (0, bytes.len(), bytes.to_vec()),
    };
    let mut out = vec![0; 2];
    out.extend(u16::try_from(len).ok()?.to_le_bytes());
    out.extend(text.to_le_bytes());
    out.extend(wide(key));
    for part in std::iter::once(&value).chain(inside) {
        if !part.is_empty() {
            pad(&mut out);
            out.extend(part);
        }
    }
    let len = u16::try_from(out.len()).ok()?;
    out[..2].copy_from_slice(&len.to_le_bytes());
    Some(out)
}
