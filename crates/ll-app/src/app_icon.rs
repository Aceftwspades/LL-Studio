//! The app's own icon (drawn by `packaging/icon/draw.py`), where a window has
//! to be given it. The exe has it from `build.rs`, a Mac's app from its bundle.

use eframe::egui::IconData;

/// For the title bar and the taskbar, which shrink this one picture as they
/// need. A Mac's Dock shows the bundle's icon, which has a drawing for each
/// size: a picture given here would take its place, so there it's empty.
pub(crate) fn window() -> IconData {
    if cfg!(target_os = "macos") {
        return IconData::default();
    }
    let picture = include_bytes!("../assets/icon/window.png");
    eframe::icon_data::from_png_bytes(picture).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `build.rs` made for Windows' linker.
    const RESOURCES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ll-studio.res"));

    fn word(data: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
    }

    fn long(data: &[u8], at: usize) -> usize {
        u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
    }

    /// The kind, number and data of everything in the file.
    fn resources() -> Vec<(u16, u16, &'static [u8])> {
        let mut found = Vec::new();
        let mut rest = RESOURCES;
        while !rest.is_empty() {
            let (len, head) = (long(rest, 0), long(rest, 4));
            assert_eq!((word(rest, 8), word(rest, 12)), (0xFFFF, 0xFFFF));
            found.push((word(rest, 10), word(rest, 14), &rest[head..head + len]));
            rest = &rest[(head + len).next_multiple_of(4)..];
        }
        found
    }

    #[test]
    fn the_window_has_it_except_on_a_mac() {
        let icon = window();
        if cfg!(target_os = "macos") {
            assert!(icon.is_empty());
            return;
        }
        assert_eq!((icon.width, icon.height), (128, 128));
        // Clear outside the round piece, in the rim's colour: it's shrunk
        // without regard to what's clear, and black would darken its edge.
        assert_eq!(icon.rgba[..4], [0x8A, 0x5A, 0x30, 0]);
        let middle = 4 * (128 * 64 + 64);
        assert_eq!(icon.rgba[middle + 3], 255);
    }

    #[test]
    fn the_exe_has_every_picture_of_it() {
        let all = resources();
        assert_eq!(all[0], (0, 0, &[][..]), "a file starts with nothing");
        let (_, _, list) = all.iter().find(|(kind, ..)| *kind == 14).unwrap();
        assert_eq!((word(list, 0), word(list, 2)), (0, 1));
        let sizes: Vec<usize> = (0..usize::from(word(list, 4)))
            .map(|i| {
                let line = &list[6 + 14 * i..][..14];
                let picture = all
                    .iter()
                    .find(|(k, id, _)| (*k, *id) == (3, word(line, 12)));
                let (.., data) = picture.unwrap();
                assert_eq!(data.len(), long(line, 8));
                // The large one is a PNG, which has its size the other way
                // round; the others say theirs with the mask's height added.
                let size = if data.starts_with(b"\x89PNG") {
                    u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize
                } else {
                    assert_eq!(long(data, 8), 2 * long(data, 4));
                    long(data, 4)
                };
                assert_eq!(size % 256, usize::from(line[0]));
                size
            })
            .collect();
        assert_eq!(sizes, [256, 64, 48, 40, 32, 24, 20, 16]);
    }

    #[test]
    fn windows_calls_it_by_its_name() {
        let all = resources();
        let (.., info) = all.iter().find(|(kind, ..)| *kind == 16).unwrap();
        assert_eq!(usize::from(word(info, 0)), info.len());
        // The numbers come after the key, at a multiple of four.
        assert_eq!(long(info, 40), 0xFEEF_04BD);
        let wide =
            |words: &str| -> Vec<u8> { words.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let place = |words: &str| {
            let words = wide(words);
            info.windows(words.len()).position(|w| w == words)
        };
        let key = place("FileDescription\0").unwrap();
        assert_eq!(key % 4, 2);
        // Its value's length in characters, then the value itself.
        assert_eq!(usize::from(word(info, key - 4)), "LL Studio\0".len());
        let value = (key + wide("FileDescription\0").len()).next_multiple_of(4);
        assert!(info[value..].starts_with(&wide("LL Studio\0")));
        assert!(place(concat!("ProductVersion\0", env!("CARGO_PKG_VERSION"))).is_some());
    }
}
