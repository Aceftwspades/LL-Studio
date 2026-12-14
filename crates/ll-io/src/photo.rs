//! Photos for photo stacks (PLAN M9): a picture's brightness, decoded
//! from its bytes (the shell reads the file). PNG and JPEG, told apart
//! by their first bytes; a JPEG is turned upright by its EXIF
//! orientation, as phones save them.

/// A photo's brightness (PNG or JPEG): width, height and luma per pixel,
/// 0–1, rows top first, the picture the way up it was taken.
///
/// # Errors
/// If the bytes aren't a PNG or JPEG it can decode.
pub fn brightness(bytes: &[u8]) -> Result<(usize, usize, Vec<f64>), String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        luma(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes)
    } else {
        Err("isn't a PNG or JPEG picture".to_owned())
    }
}

/// A JPEG's brightness, turned upright by its EXIF orientation.
///
/// # Errors
/// If the bytes aren't a JPEG it can decode.
pub fn jpeg(bytes: &[u8]) -> Result<(usize, usize, Vec<f64>), String> {
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
    let pixels = dec.decode().map_err(|e| format!("{e:?}"))?;
    let (w, h) = dec
        .dimensions()
        .ok_or_else(|| "the picture has no size".to_owned())?;
    if pixels.len() < w * h {
        return Err("the picture is cut short".to_owned());
    }
    let v: Vec<f64> = pixels[..w * h]
        .iter()
        .map(|&p| f64::from(p) / 255.0)
        .collect();
    let turn = dec.exif().and_then(|e| orientation(e)).unwrap_or(1);
    Ok(upright(w, h, v, turn))
}

/// The EXIF orientation (1–8) in `exif` (starting at the TIFF header).
fn orientation(exif: &[u8]) -> Option<u16> {
    let big = match exif.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b = exif.get(at..at + 2)?;
        Some(if big {
            u16::from_be_bytes([b[0], b[1]])
        } else {
            u16::from_le_bytes([b[0], b[1]])
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b = exif.get(at..at + 4)?;
        Some(if big {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let n = usize::from(u16_at(ifd)?);
    (0..n).find_map(|k| {
        let e = ifd + 2 + 12 * k;
        (u16_at(e)? == 0x0112).then(|| u16_at(e + 8)).flatten()
    })
}

/// `v` (`w` × `h`) turned upright from EXIF orientation `o`.
fn upright<T: Copy + Default>(w: usize, h: usize, v: Vec<T>, o: u16) -> (usize, usize, Vec<T>) {
    if !(2..=8).contains(&o) {
        return (w, h, v);
    }
    // Orientations 5–8 swap the sides.
    let (ow, oh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![T::default(); w * h];
    for y in 0..oh {
        for x in 0..ow {
            // The stored pixel shown at (x, y).
            let (sx, sy) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            out[y * ow + x] = v[sy * w + sx];
        }
    }
    (ow, oh, out)
}

/// A photo's colours (PNG or JPEG): width, height and RGB per pixel, rows
/// top first, the picture the way up it was taken (transparency over
/// white). For depth estimation, which looks at colour.
///
/// # Errors
/// If the bytes aren't a PNG or JPEG it can decode.
pub fn rgb(bytes: &[u8]) -> Result<(usize, usize, Vec<[u8; 3]>), String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info().map_err(|e| e.to_string())?;
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| "the picture is too large".to_owned())?;
        let mut buf = vec![0; size];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let (w, h) = (info.width as usize, info.height as usize);
        let ch = match info.color_type {
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => return Err("an indexed PNG wasn't expanded".to_owned()),
        };
        let mut v = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = &buf[y * info.line_size..];
            for x in 0..w {
                let p = &row[x * ch..x * ch + ch];
                let (c, a) = match ch {
                    1 => ([p[0]; 3], 255),
                    2 => ([p[0]; 3], p[1]),
                    3 => ([p[0], p[1], p[2]], 255),
                    _ => ([p[0], p[1], p[2]], p[3]),
                };
                // Over white: c·a + 255·(1 − a), in 0–255.
                let over = |c: u8| {
                    let (c, a) = (u32::from(c), u32::from(a));
                    u8::try_from((c * a + 255 * (255 - a) + 127) / 255).unwrap_or(u8::MAX)
                };
                v.push(c.map(over));
            }
        }
        Ok((w, h, v))
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        use zune_core::colorspace::ColorSpace;
        use zune_core::options::DecoderOptions;
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut dec =
            zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
        let pixels = dec.decode().map_err(|e| format!("{e:?}"))?;
        let (w, h) = dec
            .dimensions()
            .ok_or_else(|| "the picture has no size".to_owned())?;
        if pixels.len() < w * h * 3 {
            return Err("the picture is cut short".to_owned());
        }
        let v: Vec<[u8; 3]> = pixels[..w * h * 3]
            .chunks_exact(3)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        let turn = dec.exif().and_then(|e| orientation(e)).unwrap_or(1);
        Ok(upright(w, h, v, turn))
    } else {
        Err("isn't a PNG or JPEG picture".to_owned())
    }
}

/// A PNG photo's brightness: its width, height and Rec. 709 luma per
/// pixel (0–1, rows top first; transparency over white).
///
/// # Errors
/// If the bytes aren't a PNG it can decode.
pub fn luma(bytes: &[u8]) -> Result<(usize, usize, Vec<f64>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "the picture is too large".to_owned())?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("an indexed PNG wasn't expanded".to_owned()),
    };
    let mut v = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &buf[y * info.line_size..];
        for x in 0..w {
            let p = &row[x * ch..x * ch + ch];
            let f = |c: u8| f64::from(c) / 255.0;
            let (l, a) = match ch {
                1 => (f(p[0]), 1.0),
                2 => (f(p[0]), f(p[1])),
                3 => (0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]), 1.0),
                _ => (
                    0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]),
                    f(p[3]),
                ),
            };
            v.push(l * a + (1.0 - a));
        }
    }
    Ok((w, h, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, colour: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(colour);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().unwrap_or_else(|e| unreachable!("{e}"));
            wr.write_image_data(data)
                .unwrap_or_else(|e| unreachable!("{e}"));
        }
        out
    }

    #[test]
    fn exif_orientations_turn_the_picture_upright() {
        // 2 × 1: dark, light. Turned a quarter clockwise (6) it's 1 × 2.
        let (w, h, v) = upright(2, 1, vec![0.0, 1.0], 6);
        assert_eq!((w, h), (1, 2));
        assert!(v[0] < 0.5 && v[1] > 0.5);
        let (_, _, v) = upright(2, 1, vec![0.0, 1.0], 3);
        assert!(v[0] > 0.5);
        // A little-endian TIFF header with one entry: orientation 8.
        let exif = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 8, 0, 0, 0,
        ];
        assert_eq!(orientation(&exif), Some(8));
        assert!(brightness(b"GIF89a").is_err());
    }

    #[test]
    fn grey_colour_and_transparent_pixels_read_as_brightness() {
        // Grey: black then white.
        let (w, h, v) = luma(&png(2, 1, png::ColorType::Grayscale, &[0, 255]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!((w, h), (2, 1));
        assert!(v[0] < 0.01 && v[1] > 0.99);
        // Colour: pure green is brighter than pure blue (Rec. 709).
        let (_, _, v) = luma(&png(2, 1, png::ColorType::Rgb, &[0, 255, 0, 0, 0, 255]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(v[0] > 0.7 && v[1] < 0.1);
        // Fully transparent reads as white.
        let (_, _, v) = luma(&png(1, 1, png::ColorType::Rgba, &[0, 0, 0, 0]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(v[0] > 0.99);
        assert!(luma(b"not a png").is_err());
    }

    #[test]
    fn colours_read_as_rgb_transparency_over_white() {
        let (w, h, v) = rgb(&png(2, 1, png::ColorType::Rgb, &[255, 0, 0, 0, 0, 255]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!((w, h), (2, 1));
        assert_eq!(v, [[255, 0, 0], [0, 0, 255]]);
        let (_, _, v) = rgb(&png(1, 1, png::ColorType::Rgba, &[0, 0, 0, 0]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(v, [[255, 255, 255]]);
        let (_, _, v) = rgb(&png(1, 1, png::ColorType::Grayscale, &[128]))
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(v, [[128, 128, 128]]);
        assert!(rgb(b"GIF89a").is_err());
    }
}
