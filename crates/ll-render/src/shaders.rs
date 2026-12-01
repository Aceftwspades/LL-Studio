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
};
@group(0) @binding(0) var<uniform> u: U;

struct VIn {
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) wall: f32,
    @location(3) at: vec3<f32>,
    @location(4) col: vec3<f32>,
    // x: art layer (-1: another part); y: kind (0 wood, 1 opal acrylic,
    // 2 plain, 3 the backdrop).
    @location(5) info: vec2<f32>,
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

/// The scene pass: lit, shadowed, in linear HDR.
pub(crate) fn scene() -> String {
    format!(
        "{COMMON}
@group(0) @binding(1) var smap: texture_depth_2d;
@group(0) @binding(2) var scmp: sampler_comparison;

struct VOut {{
    @builtin(position) pos: vec4<f32>,
    @location(0) w: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) col: vec3<f32>,
    @location(3) wall: f32,
    @location(4) @interpolate(flat) info: vec2<f32>,
}};

@vertex fn vs(i: VIn) -> VOut {{
    var o: VOut;
    let w = place(i);
    o.pos = u.view_proj * vec4<f32>(w, 1.0);
    o.w = w;
    o.n = i.n;
    o.col = i.col;
    o.wall = i.wall;
    o.info = i.info;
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
fn shadow(w: vec3<f32>, n: vec3<f32>) -> f32 {{
    let texel = u.light.w;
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
        let q = clamp(vec2<i32>((uv + DISC[k] * 10.0 / size) * size), vec2<i32>(0, 0), top);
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
        lit = lit + textureSampleCompareLevel(smap, scmp, uv + DISC[k] * r / size, d);
    }}
    return lit / 16.0;
}}

fn hash(p: vec2<f32>) -> f32 {{
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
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
    let lines = 0.5 + 0.5 * sin((g.y + wobble) * 3.7);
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
            albedo = albedo * grain(v.w.xy);
        }}
    }}
    let l = normalize(u.light.xyz);
    let s = shadow(v.w, n);
    let key = max(dot(n, l), 0.0) * s;
    let fill = max(dot(n, normalize(vec3<f32>(0.6, -0.15, 0.8))), 0.0);
    let ambient = 0.14 + 0.08 * n.z + 0.04 * n.y;
    let light = key * 2.8 + fill * 0.26 + ambient;
    return vec4<f32>(albedo * light * u.p1.z, 1.0);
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

@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(hdr, vec2<i32>(p.xy), 0).rgb;
    return vec4<f32>(agx_eotf(look(agx(c))), 1.0);
}
";
