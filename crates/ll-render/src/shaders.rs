//! The renderer's WGSL.

/// Uniforms, vertex and instance inputs, shared by the scene and shadow
/// passes.
const COMMON: &str = r"
struct U {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    // xyz: the camera.
    cam: vec4<f32>,
    // xyz: towards the light; w: a shadow-map texel, mm.
    light: vec4<f32>,
    // x: explode; y: solo layer (-1: none); z: cut-away x, mm; w: the
    // light's depth range, mm.
    p0: vec4<f32>,
    // x: 1 when the grain runs along x; y: the stack's back, mm;
    // z: exposure; w: the light's angular size (tan).
    p1: vec4<f32>,
    // x: smoke halo; y: contact shading; z: the cut fields' half-size, mm;
    // w: art layers.
    p2: vec4<f32>,
    // xy: the cut fields' centre, mm; z: layer to layer, mm; w: the back
    // layer's back face, mm.
    p3: vec4<f32>,
    // x: the layers' thickness, mm; yz: this tile's place in the whole
    // picture, pixels.
    p4: vec4<f32>,
    // A lamp's bulb: xyz its centre, mm; w its power (0: off).
    p5: vec4<f32>,
    // x: the bulb's radius; y: the shade's distance from it, mm; z: the
    // transmission map's face, texels; w: 1 at night (the room dark).
    p6: vec4<f32>,
    // The LEDs' light maps (glow.rs): x 1 when on; y the surface behind
    // the stack's z, mm; z its slice; w 1 when it's lit from behind (a
    // backlit piece's diffuser).
    p7: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

struct VIn {
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) wall: f32,
    // Where the point lay in the flat, mm.
    @location(7) uv: vec2<f32>,
    @location(3) at: vec3<f32>,
    @location(4) col: vec3<f32>,
    // x: art layer (-1: another part); y: kind (0 wood, 1 opal acrylic,
    // 2 plain, 3 the backdrop, 4 a bulb's glass).
    @location(5) info: vec2<f32>,
    // Where the part's origin lies in its wood's grain, mm.
    @location(6) grain: vec2<f32>,
    // Its colour under lamps at night (`col` is made for daylight: look.rs).
    @location(8) dark: vec3<f32>,
};

// Exploded view: every part's back face moves out from the stack's back
// in proportion; the backdrop stays put.
fn place(i: VIn) -> vec3<f32> {
    let back = u.p1.y;
    let z = select(back + (i.at.z - back) * (1.0 + u.p0.x), i.at.z, i.info.y > 2.5);
    return vec3<f32>(i.p.x + i.at.x, i.p.y + i.at.y, i.p.z + z);
}
";

/// The shadow pass: depth from the light. Cut-away and solo leave the
/// same parts out of the shadow as out of the picture.
pub(crate) fn shadow() -> String {
    format!(
        "{COMMON}
struct SOut {{
    @builtin(position) pos: vec4<f32>,
    @location(0) x: f32,
    @location(1) @interpolate(flat) info: vec2<f32>,
}};

@vertex fn vs(i: VIn) -> SOut {{
    var o: SOut;
    let w = place(i);
    o.pos = u.light_vp * vec4<f32>(w, 1.0);
    o.x = w.x;
    o.info = i.info;
    return o;
}}

@fragment fn fs(v: SOut) {{
    if (u.p0.y >= 0.0 && abs(v.info.x - u.p0.y) > 0.5) {{
        discard;
    }}
    if (v.x > u.p0.z) {{
        discard;
    }}
}}
"
    )
}

/// The transmission map's pass, one cube face at a time (bulb.rs): 0
/// wherever something stops the bulb's light, the bulb's own glass
/// excepted; solo and the cut-away leave out what they leave out of the
/// picture.
pub(crate) fn cube() -> String {
    format!(
        "{COMMON}
struct Face {{
    vp: mat4x4<f32>,
}};
@group(1) @binding(0) var<uniform> face: Face;

struct COut {{
    @builtin(position) pos: vec4<f32>,
    @location(0) x: f32,
    @location(1) @interpolate(flat) info: vec2<f32>,
}};

@vertex fn vs(i: VIn) -> COut {{
    var o: COut;
    let w = place(i);
    o.pos = face.vp * vec4<f32>(w, 1.0);
    o.x = w.x;
    o.info = i.info;
    return o;
}}

@fragment fn fs(v: COut) -> @location(0) vec4<f32> {{
    if (v.info.y > 3.5) {{
        discard;
    }}
    if (u.p0.y >= 0.0 && abs(v.info.x - u.p0.y) > 0.5) {{
        discard;
    }}
    if (v.x > u.p0.z) {{
        discard;
    }}
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}}
"
    )
}

/// One level of the transmission map's mip chain from the level above:
/// each texel the mean of its four, sampled bilinearly at their shared
/// corner.
pub(crate) const MIP: &str = r"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(src)) / 2.0;
    return textureSampleLevel(src, samp, p.xy / size, 0.0);
}
";

/// The scene pass: lit, shadowed, in linear HDR.
pub(crate) fn scene() -> String {
    let (range, fade) = (crate::field::RANGE, crate::field::RANGE / 2.0);
    format!(
        "{COMMON}
@group(0) @binding(1) var smap: texture_depth_2d;
@group(0) @binding(2) var scmp: sampler_comparison;
@group(0) @binding(3) var fields: texture_2d_array<f32>;
@group(0) @binding(4) var fsamp: sampler;
@group(0) @binding(5) var trans: texture_cube<f32>;
@group(0) @binding(6) var tsamp: sampler;
@group(0) @binding(7) var glow: texture_2d_array<f32>;

// The LEDs' light at xy on light map k (an art layer's front face, or the
// surface behind the stack), over the cut fields' square.
fn led_light(xy: vec2<f32>, k: i32) -> vec3<f32> {{
    let h = u.p2.z;
    let uv = vec2<f32>(xy.x - u.p3.x + h, u.p3.y + h - xy.y) / (2.0 * h);
    // None baked outside the square (the texture would smear its edge).
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {{
        return vec3<f32>(0.0);
    }}
    // Faded out over the square's last tenth, so the wall's light has no
    // edge where the bake stops.
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    return textureSampleLevel(glow, fsamp, uv, k, 0.0).rgb * smoothstep(0.0, 0.1, edge);
}}

// A lamp's bulb's light at w (bulb.rs): warm white, falling off with the
// square of the distance. The room sees it through the shade: the
// transmission map, blurred by the bulb's size seen past the shade (the
// penumbra's tan, in the map's texels, picks the level).
fn bulb(w: vec3<f32>, n: vec3<f32>, room: bool, px: vec2<f32>) -> vec3<f32> {{
    let to = u.p5.xyz - w;
    let d = max(length(to), 1.0);
    let l = to / d;
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 0.0) {{
        return vec3<f32>(0.0);
    }}
    var t = 1.0;
    if (room) {{
        // The penumbra's half-angle (tan) past the shade, and a dozen taps
        // over that disc at a level a quarter its size: smooth, where one
        // tap of a coarse level shows its texels. The disc turns per pixel.
        let ds = max(u.p6.y, 1.0);
        let cone = u.p6.x * max(d - ds, 0.0) / (ds * d);
        let lod = max(log2(max(cone * u.p6.z, 1.0)) - 2.0, 0.0);
        let dir = -l;
        let side = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(dir.y) > 0.9);
        let t1 = normalize(cross(dir, side));
        let t2 = cross(dir, t1);
        let turn = 6.2831853 * fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
        let rot = mat2x2<f32>(cos(turn), sin(turn), -sin(turn), cos(turn));
        var sum = 0.0;
        for (var k = 0; k < 12; k = k + 1) {{
            let o = rot * DISC[k] * cone;
            sum = sum + textureSampleLevel(trans, tsamp, dir + t1 * o.x + t2 * o.y, lod).r;
        }}
        t = sum / 12.0;
    }}
    return vec3<f32>(1.0, 0.76, 0.52) * u.p5.w * ndl * t / (d * d);
}}

// The signed distance (mm) from xy to art layer k's nearest cut: negative
// on its material, positive over its holes and outside it (field.rs).
fn cut_distance(xy: vec2<f32>, k: i32) -> f32 {{
    let h = u.p2.z;
    let uv = vec2<f32>(xy.x - u.p3.x + h, u.p3.y + h - xy.y) / (2.0 * h);
    return textureSampleLevel(fields, fsamp, uv, k, 0.0).r;
}}

// The share of the sky hidden by a sheet whose front face is `height` mm
// above this point and whose cut edge is `d` mm away (d < 0: under it):
// the view factor of a half-plane with its edge wall, ½(1 − d/√(d² + h²)).
// A glued layer's 3 mm wall hides half the sky at its foot and 15% of it
// 3 mm out. It fades to nothing where the field runs out.
fn occluded(d: f32, height: f32) -> f32 {{
    let f = 0.5 * (1.0 - d / sqrt(d * d + height * height));
    return f * (1.0 - smoothstep({fade:?}, {range:?}, d));
}}

struct VOut {{
    @builtin(position) pos: vec4<f32>,
    @location(0) w: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) col: vec3<f32>,
    @location(3) wall: f32,
    @location(4) @interpolate(flat) info: vec2<f32>,
    // In the wood's grain, mm.
    @location(5) g: vec2<f32>,
}};

@vertex fn vs(i: VIn) -> VOut {{
    var o: VOut;
    let w = place(i);
    o.pos = u.view_proj * vec4<f32>(w, 1.0);
    o.w = w;
    o.n = i.n;
    o.col = mix(i.col, i.dark, u.p6.w);
    o.wall = i.wall;
    o.info = i.info;
    o.g = i.uv + i.grain;
    return o;
}}

var<private> DISC: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2<f32>(-0.942, -0.399), vec2<f32>(0.946, -0.769), vec2<f32>(-0.094, -0.929),
    vec2<f32>(0.345, 0.294), vec2<f32>(-0.916, 0.458), vec2<f32>(-0.815, -0.879),
    vec2<f32>(-0.383, 0.277), vec2<f32>(0.975, 0.756), vec2<f32>(0.443, -0.975),
    vec2<f32>(0.537, -0.474), vec2<f32>(-0.265, -0.419), vec2<f32>(0.792, 0.191),
    vec2<f32>(-0.242, 0.997), vec2<f32>(-0.814, 0.914), vec2<f32>(0.200, 0.786),
    vec2<f32>(0.144, -0.141),
);

// Soft shadows: PCF whose radius grows with the distance from the blocker
// (a cheap PCSS), so a layer's shadow on the one behind it blurs with the
// gap: the depth cue (PLAN §9.1).
fn shadow(w: vec3<f32>, n: vec3<f32>, px: vec2<f32>) -> f32 {{
    let texel = u.light.w;
    // The disc turned per pixel (interleaved gradient noise, by the pixel's
    // place in the whole picture): where a lace's holes line up with the
    // taps, a fixed disc leaves speckles in a wide penumbra; turned, they
    // become fine noise that supersampling averages away.
    let turn = 6.2831853 * fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    let rot = mat2x2<f32>(cos(turn), sin(turn), -sin(turn), cos(turn));
    let lp = u.light_vp * vec4<f32>(w + n * texel * 1.5, 1.0);
    let ndc = lp.xyz / lp.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0 || ndc.z > 1.0) {{
        return 1.0;
    }}
    let d = ndc.z - 0.0004;
    let size = vec2<f32>(textureDimensions(smap));
    let top = vec2<i32>(textureDimensions(smap)) - vec2<i32>(1, 1);
    var sum = 0.0;
    var cnt = 0.0;
    for (var k = 0; k < 16; k = k + 1) {{
        let q = clamp(vec2<i32>((uv + rot * DISC[k] * 10.0 / size) * size), vec2<i32>(0, 0), top);
        let b = textureLoad(smap, q, 0);
        if (b < d) {{
            sum = sum + b;
            cnt = cnt + 1.0;
        }}
    }}
    if (cnt < 0.5) {{
        return 1.0;
    }}
    let gap_mm = (d - sum / cnt) * u.p0.w;
    let r = clamp(gap_mm * u.p1.w / texel + 1.0, 1.0, 16.0);
    var lit = 0.0;
    for (var k = 0; k < 16; k = k + 1) {{
        lit = lit + textureSampleCompareLevel(smap, scmp, uv + rot * DISC[k] * r / size, d);
    }}
    return lit / 16.0;
}}

// An integer hash of a cell (exact on every GPU, at any distance from the
// origin, where the usual fract(sin(…)) loses its precision).
fn hash(p: vec2<f32>) -> f32 {{
    let c = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    var h = (c.x * 1597334677u) ^ (c.y * 3812015801u);
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = h ^ (h >> 13u);
    return f32(h >> 8u) / 16777216.0;
}}

fn noise(p: vec2<f32>) -> f32 {{
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), s.x),
               mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}}

// Grain in the sheet's plane: fine lines along the grain, wandering.
fn grain(xy: vec2<f32>) -> f32 {{
    let g = select(xy.yx, xy, u.p1.x > 0.5);
    let wobble = noise(vec2<f32>(g.x * 0.02, g.y * 0.08)) * 6.0 + noise(g * 0.3) * 0.6;
    // The phase reduced to one turn first: sheets lie metres out.
    let phase = (g.y + wobble) * 3.7;
    let lines = 0.5 + 0.5 * sin(phase - floor(phase / 6.2831853) * 6.2831853);
    let fleck = noise(vec2<f32>(g.x * 0.6, g.y * 4.0));
    return mix(0.94, 1.05, lines * 0.7 + fleck * 0.3);
}}

@fragment fn fs(v: VOut) -> @location(0) vec4<f32> {{
    let layer = v.info.x;
    let kind = v.info.y;
    let backdrop = kind > 2.5;
    if (!backdrop && u.p0.y >= 0.0 && abs(layer - u.p0.y) > 0.5) {{
        discard;
    }}
    if (!backdrop && v.w.x > u.p0.z) {{
        discard;
    }}
    let n = normalize(v.n);
    let view = normalize(u.cam.xyz - v.w);
    // A lit bulb glows.
    if (kind > 3.5 && u.p6.w > 0.5) {{
        return vec4<f32>(v.col * 8.0 * u.p1.z, 1.0);
    }}
    // Seen through the cut: the inside of a slab, a flat core colour.
    if (!backdrop && dot(n, view) < 0.0) {{
        return vec4<f32>(v.col * 0.55 * u.p1.z, 1.0);
    }}
    var albedo = v.col;
    let is_wall = abs(n.z) < 0.5;
    if (kind < 0.5) {{
        if (is_wall) {{
            // Char across the wall's depth: darkest where the beam entered.
            albedo = mix(vec3<f32>(0.030, 0.016, 0.008), vec3<f32>(0.085, 0.047, 0.024), v.wall);
        }} else {{
            albedo = albedo * grain(v.g);
        }}
    }}
    // The cut fields (PLAN §9.1). `sky`: how much sky light gets here.
    var sky = 1.0;
    let layers = i32(u.p2.w + 0.5);
    let spread = 1.0 + u.p0.x;
    if (kind < 0.5 && layer >= 0.0 && n.z > 0.5) {{
        let k = i32(layer + 0.5);
        if (k < layers && u.p2.x > 0.0) {{
            // The smoke stain on the beam's entry face, round its own cuts.
            let d = abs(cut_distance(v.w.xy, k));
            let smoke = u.p2.x * exp(-d / 1.2);
            albedo = mix(albedo, albedo * vec3<f32>(0.45, 0.33, 0.22), smoke);
        }}
        // Contact shading from the two layers in front (unless soloed).
        if (u.p0.y < 0.0 && u.p2.y > 0.0) {{
            for (var j = 1; j <= 2; j = j + 1) {{
                if (k + j < layers) {{
                    let d = cut_distance(v.w.xy, k + j);
                    sky = sky * (1.0 - occluded(d, f32(j) * u.p3.z * spread));
                }}
            }}
        }}
    }}
    if (backdrop && layers > 0 && u.p2.y > 0.0 && v.w.x < u.p0.z) {{
        // The piece's contact shadow on the wall: from its back layer, or
        // the soloed one.
        let k = select(0, i32(u.p0.y + 0.5), u.p0.y >= 0.0);
        let back = u.p1.y;
        let z = back + (u.p3.w + f32(k) * u.p3.z - back) * spread;
        sky = 1.0 - occluded(cut_distance(v.w.xy, k), z + u.p4.x - v.w.z);
    }}
    sky = mix(1.0, sky, u.p2.y);
    let l = normalize(u.light.xyz);
    let s = shadow(v.w, n, v.pos.xy + u.p4.yz);
    let key = max(dot(n, l), 0.0) * s;
    let fill = max(dot(n, normalize(vec3<f32>(0.6, -0.15, 0.8))), 0.0);
    let ambient = 0.14 + 0.08 * n.z + 0.04 * n.y;
    // At night the room's light is a glimmer and the bulb lights the scene.
    let night = u.p6.w;
    // (At night some of the bulb's light comes back off the room.)
    let light = key * 2.8 * mix(1.0, 0.005, night) + (fill * 0.26 + ambient) * sky * mix(1.0, 0.06, night);
    var c = albedo * light;
    if (u.p5.w > 0.0) {{
        c = c + albedo * bulb(v.w, n, backdrop, v.pos.xy + u.p4.yz);
    }}
    // The LEDs: on an art layer's front face, on the surface behind the
    // stack (facing it), and through a backlit diffuser.
    if (u.p7.x > 0.5 && n.z > 0.5) {{
        let back = i32(u.p7.z + 0.5);
        if (kind < 0.5 && layer >= 0.0) {{
            c = c + albedo * led_light(v.w.xy, i32(layer + 0.5));
        }} else if (u.p7.w > 0.5 && kind > 0.5 && kind < 1.5) {{
            // Opal acrylic passes about half the light and scatters it.
            c = c + v.col * 0.5 * led_light(v.w.xy, back);
        }} else if (u.p7.w < 0.5 && (layer < 0.0 || backdrop) && abs(v.w.z - u.p7.y) < 1.0) {{
            c = c + albedo * led_light(v.w.xy, back);
        }}
    }}
    return vec4<f32>(c * u.p1.z, 1.0);
}}
"
    )
}

/// The tone map: AgX (Benjamin Wrensch's minimal fit of Troy Sobotka's
/// AgX), from the resolved HDR image to the sRGB output.
pub(crate) const TONEMAP: &str = r"
@group(0) @binding(0) var hdr: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn agx(c: vec3<f32>) -> vec3<f32> {
    let inset = mat3x3<f32>(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var v = inset * max(c, vec3<f32>(1e-10));
    v = clamp(log2(v), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    return contrast(v);
}

// AgX's punchy look (an ASC CDL power and saturation), milder: base AgX
// reads flat and washed out for wood.
fn look(c: vec3<f32>) -> vec3<f32> {
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let v = pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.2));
    return vec3<f32>(luma) + 1.25 * (v - vec3<f32>(luma));
}

fn agx_eotf(c: vec3<f32>) -> vec3<f32> {
    let outset = mat3x3<f32>(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    // Linear again for the sRGB target, which encodes.
    return pow(max(outset * c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

// The resolved colour is premultiplied where the background is clear (a
// transparent still): unpremultiplied first, since the tone map isn't
// linear.
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(hdr, vec2<i32>(p.xy), 0);
    let a = clamp(c.a, 0.0, 1.0);
    return vec4<f32>(agx_eotf(look(agx(c.rgb / max(a, 1e-4)))), a);
}
";
