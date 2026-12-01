//! Contract linter: accepts only the SVG subset the writer emits (module docs of
//! [`super`]) and reports every violation with its line number.
//!
//! It runs on the **final bytes** before export (ARCHITECTURE §4, S13), so a
//! writer bug can't reach the laser.

use super::Op;

/// One contract violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintError {
    /// 1-based line.
    pub line: usize,
    /// What's wrong.
    pub message: String,
}

impl std::fmt::Display for LintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// Parses a contract number: `-?digits(.digits{1,3})?` → µm.
fn num_um(s: &str) -> Option<i64> {
    let (neg, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || (body.contains('.') && !digits(frac)) || frac.len() > 3 || int.len() > 7 {
        return None;
    }
    let mut v: i64 = int.parse().ok()?;
    v *= 1000;
    let f: i64 = format!("{frac:0<3}").parse().ok()?;
    v += f;
    Some(if neg { -v } else { v })
}

/// `name="value"` pairs of a tag body.
fn attrs(body: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut rest = body.trim();
    while !rest.is_empty() {
        let eq = rest
            .find('=')
            .ok_or_else(|| format!("malformed attribute near `{rest}`"))?;
        let name = rest[..eq].trim().to_owned();
        let after = rest[eq + 1..].trim_start();
        let after = after
            .strip_prefix('"')
            .ok_or_else(|| format!("attribute `{name}` must use double quotes"))?;
        let end = after
            .find('"')
            .ok_or_else(|| format!("unterminated attribute `{name}`"))?;
        out.push((name, after[..end].to_owned()));
        rest = after[end + 1..].trim_start();
    }
    Ok(out)
}

/// Widest micro-tab gap in a release outline, µm.
pub const TAB_GAP_MAX: i64 = 1_000;

struct Ctx {
    errors: Vec<LintError>,
    w: i64,
    h: i64,
}

impl Ctx {
    fn err(&mut self, line: usize, message: impl Into<String>) {
        self.errors.push(LintError {
            line,
            message: message.into(),
        });
    }

    fn check_point(&mut self, line: usize, x: i64, y: i64) {
        if x < 0 || y < 0 || x > self.w || y > self.h {
            self.err(
                line,
                format!("point ({}, {}) µm lies outside the sheet", x, y),
            );
        }
    }

    fn check_d(&mut self, line: usize, d: &str, op: Option<Op>) {
        let mut tokens: Vec<String> = Vec::new();
        for raw in d.split([' ', ',']) {
            if raw.is_empty() {
                continue;
            }
            let mut chars = raw.chars();
            match chars.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    tokens.push(c.to_string());
                    let tail: String = chars.collect();
                    if !tail.is_empty() {
                        tokens.push(tail);
                    }
                }
                _ => tokens.push(raw.to_owned()),
            }
        }
        let mut i = 0;
        let mut subpath_open = false;
        // Open subpaths of a cut or release path: (start, end), µm.
        let mut open: Vec<((i64, i64), (i64, i64))> = Vec::new();
        let (mut cx, mut cy) = (0i64, 0i64);
        let mut start = (0i64, 0i64);
        let take = |n: usize, i: &mut usize, ctx: &mut Ctx| -> Option<Vec<i64>> {
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let t = tokens.get(*i)?;
                match num_um(t) {
                    Some(x) => v.push(x),
                    None => {
                        ctx.err(
                            line,
                            format!("`{t}` is not a contract number (at most 3 decimals)"),
                        );
                        return None;
                    }
                }
                *i += 1;
            }
            Some(v)
        };
        if tokens.first().map(String::as_str) != Some("M") {
            self.err(line, "path data must start with `M`");
            return;
        }
        while i < tokens.len() {
            let cmd = tokens[i].clone();
            i += 1;
            match cmd.as_str() {
                "M" => {
                    if subpath_open && op.is_some_and(Op::must_close) {
                        open.push((start, (cx, cy)));
                    }
                    let Some(v) = take(2, &mut i, self) else {
                        return;
                    };
                    (cx, cy) = (v[0], v[1]);
                    start = (cx, cy);
                    self.check_point(line, cx, cy);
                    subpath_open = true;
                }
                "L" | "C" => {
                    let n = if cmd == "L" { 2 } else { 6 };
                    let Some(v) = take(n, &mut i, self) else {
                        return;
                    };
                    for p in v.chunks(2) {
                        self.check_point(line, p[0], p[1]);
                    }
                    (cx, cy) = (v[n - 2], v[n - 1]);
                }
                "H" | "V" => {
                    let Some(v) = take(1, &mut i, self) else {
                        return;
                    };
                    if cmd == "H" {
                        cx = v[0];
                    } else {
                        cy = v[0];
                    }
                    self.check_point(line, cx, cy);
                }
                "A" => {
                    let Some(v) = take(7, &mut i, self) else {
                        return;
                    };
                    let (rx, ry, rot, large, sweep, x, y) =
                        (v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
                    if rx != ry || rx <= 0 {
                        self.err(
                            line,
                            "arcs must be circular with a positive radius (rx = ry > 0)",
                        );
                    }
                    if rot != 0 {
                        self.err(line, "arc rotation must be 0");
                    }
                    if ![0, 1000].contains(&large) || ![0, 1000].contains(&sweep) {
                        self.err(line, "arc flags must be 0 or 1");
                    }
                    let chord2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                    if chord2 > 4 * rx * rx {
                        self.err(line, "arc chord is longer than its diameter (LightBurn would silently change the radius)");
                    }
                    self.check_point(line, x, y);
                    (cx, cy) = (x, y);
                }
                "Z" => {
                    subpath_open = false;
                }
                other => {
                    self.err(
                        line,
                        format!(
                            "path command `{other}` is not allowed (absolute M L H V A C Z only)"
                        ),
                    );
                    return;
                }
            }
        }
        if subpath_open && op.is_some_and(Op::must_close) {
            open.push((start, (cx, cy)));
        }
        // Release outlines may be split by micro-tabs: open pieces whose every
        // end is within TAB_GAP_MAX of the start of a piece (the next one, or
        // itself with one tab). Anything else open is a broken outline.
        let tabbed = op == Some(Op::Release)
            && open.iter().all(|&(_, (ex, ey))| {
                open.iter().any(|&((sx, sy), _)| {
                    let (dx, dy) = (ex - sx, ey - sy);
                    let d2 = dx * dx + dy * dy;
                    d2 > 0 && d2 <= TAB_GAP_MAX * TAB_GAP_MAX
                })
            });
        if !open.is_empty() && !tabbed {
            self.err(
                line,
                "cut and release paths must be closed (end every subpath with `Z`; release outlines may only be broken by micro-tab gaps of at most 1 mm)",
            );
        }
    }
}

/// Lints SVG text against the contract. Empty result = pass.
pub fn lint(text: &str) -> Vec<LintError> {
    let mut ctx = Ctx {
        errors: Vec::new(),
        w: 0,
        h: 0,
    };
    if text.contains('\r') {
        ctx.err(1, "line endings must be LF only");
    }
    let mut seen_svg = false;
    let mut closed_svg = false;
    let mut pos = 0;
    while let Some(start) = text[pos..].find('<') {
        let start = pos + start;
        let line = text[..start].matches('\n').count() + 1;
        let Some(end_rel) = text[start..].find('>') else {
            ctx.err(line, "unterminated tag");
            break;
        };
        let tag = &text[start + 1..start + end_rel];
        pos = start + end_rel + 1;
        if closed_svg {
            ctx.err(line, "content after `</svg>`");
            continue;
        }
        if let Some(decl) = tag.strip_prefix("?xml") {
            if seen_svg || !decl.ends_with('?') {
                ctx.err(line, "the XML declaration must come first");
            }
            continue;
        }
        if tag == "/svg" {
            closed_svg = true;
            continue;
        }
        let self_closing = tag.ends_with('/');
        let body = tag.trim_end_matches('/');
        let (name, rest) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        let parsed = match attrs(rest) {
            Ok(a) => a,
            Err(e) => {
                ctx.err(line, e);
                continue;
            }
        };
        let get = |k: &str| parsed.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        match name {
            "svg" if !seen_svg => {
                seen_svg = true;
                let dim = |v: Option<&str>| v.and_then(|s| s.strip_suffix("mm")).and_then(num_um);
                match (dim(get("width")), dim(get("height"))) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => {
                        ctx.w = w;
                        ctx.h = h;
                        let want = format!(
                            "0 0 {} {}",
                            super::write::mm(i32::try_from(w).unwrap_or(0)),
                            super::write::mm(i32::try_from(h).unwrap_or(0))
                        );
                        if get("viewBox") != Some(want.as_str()) {
                            ctx.err(
                                line,
                                format!("viewBox must be `{want}` so that 1 unit = 1 mm"),
                            );
                        }
                    }
                    _ => ctx.err(
                        line,
                        "width and height must be positive millimetres, e.g. `width=\"300mm\"`",
                    ),
                }
                if get("xmlns") != Some("http://www.w3.org/2000/svg") {
                    ctx.err(line, "missing the SVG namespace");
                }
                for (n, _) in &parsed {
                    if !["xmlns", "width", "height", "viewBox"].contains(&n.as_str()) {
                        ctx.err(line, format!("attribute `{n}` is not allowed on <svg>"));
                    }
                }
            }
            "path" if seen_svg => {
                if !self_closing {
                    ctx.err(line, "<path> must be self-closing");
                }
                for (n, _) in &parsed {
                    if !["d", "fill", "stroke", "stroke-width", "data-ll"].contains(&n.as_str()) {
                        ctx.err(line, format!("attribute `{n}` is not allowed on <path> (no transforms, styles or ids)"));
                    }
                }
                let mut op = get("stroke").and_then(Op::from_colour);
                // A shared edge (common-line mode): tagged, on the cut layer.
                match get("data-ll") {
                    None => {}
                    Some("shared") if op == Some(Op::Cut) => op = Some(Op::Shared),
                    Some(t) => ctx.err(
                        line,
                        format!(
                            "`data-ll=\"{t}\"` must be `shared`, on a cut-layer (#FF0000) path"
                        ),
                    ),
                }
                if op.is_none() {
                    ctx.err(
                        line,
                        format!(
                            "stroke `{}` is not a layer colour 00–03",
                            get("stroke").unwrap_or("(missing)")
                        ),
                    );
                }
                match (op, get("fill")) {
                    (Some(Op::Engrave), Some(f)) if f == Op::Engrave.colour() || f == "none" => {}
                    (Some(o), Some("none")) if o != Op::Engrave => {}
                    (_, f) => ctx.err(
                        line,
                        format!(
                            "fill `{}` must be `none` (or the engrave colour on layer 00)",
                            f.unwrap_or("(missing)")
                        ),
                    ),
                }
                match get("d") {
                    Some(d) => ctx.check_d(line, d, op),
                    None => ctx.err(line, "<path> has no `d`"),
                }
            }
            other => ctx.err(
                line,
                format!("element <{other}> is not allowed (paths only)"),
            ),
        }
    }
    if !seen_svg {
        ctx.err(1, "no <svg> root element");
    } else if !closed_svg {
        ctx.err(text.lines().count().max(1), "missing `</svg>`");
    }
    ctx.errors
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120mm\" height=\"80mm\" viewBox=\"0 0 120 80\">\n  <path d=\"M60,40 A25,25 0 0 1 10,40 A25,25 0 0 1 60,40 Z\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"0.1\"/>\n</svg>\n";

    fn errs(text: &str) -> String {
        lint(text)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn accepts_the_contract() {
        assert!(lint(OK).is_empty(), "{}", errs(OK));
    }

    #[test]
    fn rejects_each_banned_construct() {
        let cases: &[(&str, &str, &str)] = &[
            ("CRLF", "\n", "LF only"),
            ("width=\"120mm\"", "width=\"120px\"", "positive millimetres"),
            (
                "viewBox=\"0 0 120 80\"",
                "viewBox=\"0 0 1200 800\"",
                "viewBox must be",
            ),
            ("#FF0000", "#FE0000", "not a layer colour"),
            ("fill=\"none\"", "fill=\"#FF0000\"", "fill `#FF0000`"),
            (" Z\"", "\"", "must be closed"),
            ("M60,40", "m60,40", "must start with `M`"),
            ("A25,25 0 0 1 10,40", "A25,20 0 0 1 10,40", "circular"),
            (
                "A25,25 0 0 1 10,40",
                "A20,20 0 0 1 10,40",
                "chord is longer",
            ),
            (
                "A25,25 0 0 1 10,40",
                "A25,25 30 0 1 10,40",
                "rotation must be 0",
            ),
            ("M60,40", "M60.1234,40", "at most 3 decimals"),
            ("M60,40", "M160,40", "outside the sheet"),
            (
                "stroke-width=\"0.1\"",
                "stroke-width=\"0.1\" transform=\"scale(2)\"",
                "not allowed on <path>",
            ),
            (
                "  <path",
                "  <rect x=\"1\" y=\"1\" width=\"2\" height=\"2\"/>\n  <path",
                "<rect> is not allowed",
            ),
            ("  <path", "  <g>\n  <path", "<g> is not allowed"),
            ("</svg>\n", "", "missing `</svg>`"),
        ];
        for (from, to, expect) in cases {
            let bad = if *from == "CRLF" {
                OK.replace('\n', "\r\n")
            } else {
                OK.replacen(from, to, 1)
            };
            let report = errs(&bad);
            assert!(
                report.contains(expect),
                "case `{from}` → `{to}`: expected `{expect}`, got:\n{report}"
            );
        }
    }

    #[test]
    fn release_paths_must_close_but_score_paths_need_not() {
        let score = OK.replace("#FF0000", "#0000FF").replace(" Z\"", "\"");
        assert!(lint(&score).is_empty(), "{}", errs(&score));
        let release = OK.replace("#FF0000", "#00E000").replace(" Z\"", "\"");
        assert!(errs(&release).contains("must be closed"));
        // A release outline split by two 0.6 mm tab gaps passes; a 5 mm gap doesn't.
        let tabbed = OK.replace("#FF0000", "#00E000").replace(
            "M60,40 A25,25 0 0 1 10,40 A25,25 0 0 1 60,40 Z",
            "M60,40.3 A25,25 0 0 1 10,40.3 M10,39.7 A25,25 0 0 1 60,39.7",
        );
        assert!(errs(&tabbed).is_empty(), "{}", errs(&tabbed));
        let broken = OK.replace("#FF0000", "#00E000").replace(
            "M60,40 A25,25 0 0 1 10,40 A25,25 0 0 1 60,40 Z",
            "M60,42.5 A25,25 0 0 1 10,42.5 M10,37.5 A25,25 0 0 1 60,37.5",
        );
        assert!(errs(&broken).contains("must be closed"));
        // Hole cuts never take tabs.
        let cut_open = OK.replace(
            "M60,40 A25,25 0 0 1 10,40 A25,25 0 0 1 60,40 Z",
            "M60,40.3 A25,25 0 0 1 10,40.3 M10,39.7 A25,25 0 0 1 60,39.7",
        );
        assert!(errs(&cut_open).contains("must be closed"));
    }

    #[test]
    fn engrave_may_be_filled() {
        let engrave = OK.replace(
            "fill=\"none\" stroke=\"#FF0000\"",
            "fill=\"#000000\" stroke=\"#000000\"",
        );
        assert!(lint(&engrave).is_empty(), "{}", errs(&engrave));
    }

    #[test]
    fn numbers() {
        assert_eq!(num_um("3.175"), Some(3175));
        assert_eq!(num_um("-0.02"), Some(-20));
        assert_eq!(num_um("12"), Some(12_000));
        for bad in ["1.2345", "1e3", ".5", "5.", "", "-", "1,5"] {
            assert_eq!(num_um(bad), None, "{bad}");
        }
    }

    #[test]
    fn shared_edges_may_be_open_but_only_tagged_and_red() {
        let path = |extra: &str, stroke: &str| {
            OK.replace(
                "<path d=\"M60,40 A25,25 0 0 1 10,40 A25,25 0 0 1 60,40 Z\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"0.1\"/>",
                &format!("<path d=\"M10,10 L50,10 L50,40\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"0.1\"{extra}/>"),
            )
        };
        // Tagged and red: an open run of shared edges is fine.
        assert!(
            lint(&path(" data-ll=\"shared\"", "#FF0000")).is_empty(),
            "{:?}",
            lint(&path(" data-ll=\"shared\"", "#FF0000"))
        );
        // Untagged, it's a broken cut.
        assert!(errs(&path("", "#FF0000")).contains("must be closed"));
        // The tag on another layer, or another tag, is refused.
        assert!(errs(&path(" data-ll=\"shared\"", "#00E000")).contains("cut-layer"));
        assert!(errs(&path(" data-ll=\"other\"", "#FF0000")).contains("must be `shared`"));
    }

    #[test]
    fn the_writer_tags_shared_edges() {
        use crate::svg::write::{Document, PathItem, write};
        use ll_core::geom::{Contour, Point, Seg};
        let open = Contour {
            start: Point::new(10_000, 10_000),
            segs: vec![
                Seg::Line {
                    to: Point::new(50_000, 10_000),
                },
                Seg::Line {
                    to: Point::new(50_000, 40_000),
                },
            ],
            closed: false,
        };
        let doc = Document {
            width_um: 120_000,
            height_um: 80_000,
            paths: vec![PathItem {
                op: Op::Shared,
                contours: vec![open],
            }],
        };
        let text = write(&doc);
        assert!(
            text.contains("stroke=\"#FF0000\"") && text.contains("data-ll=\"shared\""),
            "{text}"
        );
        assert!(lint(&text).is_empty(), "{:?}", lint(&text));
    }
}
