//! QR codes to engrave (PLAN §4a: a sound wave's optional link), from
//! Project Nayuki's `qrcodegen`, medium error correction. "QR Code" is a
//! registered trademark of DENSO WAVE INCORPORATED.

/// An engrave rectangle: x, y, width, height, µm.
pub type Rect = (i32, i32, i32, i32);

/// A code's dark modules as engrave rectangles: each row's runs merged,
/// `module` µm square, the top-left module's corner at `origin`. Returns the
/// rectangles (x, y, w, h) and the side in modules.
///
/// # Errors
/// Text too long for a QR code.
pub fn engrave(text: &str, module: i32, origin: (i32, i32)) -> Result<(Vec<Rect>, i32), String> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| "the link is too long for a QR code".to_owned())?;
    let n = code.size();
    let mut out = Vec::new();
    for y in 0..n {
        let mut x = 0;
        while x < n {
            if code.get_module(x, y) {
                let start = x;
                while x < n && code.get_module(x, y) {
                    x += 1;
                }
                out.push((
                    origin.0 + start * module,
                    origin.1 + y * module,
                    (x - start) * module,
                    module,
                ));
            } else {
                x += 1;
            }
        }
    }
    Ok((out, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_becomes_merged_rows() {
        let (rects, n) = engrave("https://example.com/our-song", 600, (0, 0)).unwrap();
        // Version 3 (29 modules) holds a 28-character link at level M.
        assert_eq!(n, 29);
        // The three finder patterns: the top-left corner's 7-module run.
        assert!(rects.contains(&(0, 0, 7 * 600, 600)));
        assert!(rects.iter().all(|r| r.2 >= 600 && r.3 == 600));
        assert!(engrave(&"x".repeat(3_000), 600, (0, 0)).is_err());
    }
}
