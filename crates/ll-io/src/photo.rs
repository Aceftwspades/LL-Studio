//! Photos for photo stacks (PLAN M9): a picture's brightness, decoded
//! from its bytes (the shell reads the file).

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
}
