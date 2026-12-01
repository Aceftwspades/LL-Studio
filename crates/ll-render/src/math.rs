//! Column-major 4×4 matrices for the camera and the light (wgpu's 0–1
//! depth range, right-handed view space looking down −z).

/// A column-major 4×4 matrix.
pub(crate) type Mat4 = [f32; 16];

/// a·b.
#[must_use]
pub(crate) fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `v` scaled to unit length.
#[must_use]
pub(crate) fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = libm::sqrtf(dot(v, v)).max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// The view from `eye` towards `target`, `up` roughly up.
#[must_use]
pub(crate) fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Mat4 {
    let f = normalize(sub(target, eye));
    let s = normalize(cross(f, up));
    let u = cross(s, f);
    [
        s[0],
        u[0],
        -f[0],
        0.0, //
        s[1],
        u[1],
        -f[1],
        0.0, //
        s[2],
        u[2],
        -f[2],
        0.0, //
        -dot(s, eye),
        -dot(u, eye),
        dot(f, eye),
        1.0,
    ]
}

/// The identity.
pub(crate) const IDENTITY: Mat4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// The rectangle `[x0, x1] × [y0, y1]` of normalised device coordinates
/// stretched over the whole target: applied after a projection, it renders
/// one tile of a bigger picture.
#[must_use]
pub(crate) fn crop(x0: f32, y0: f32, x1: f32, y1: f32) -> Mat4 {
    let (w, h) = (x1 - x0, y1 - y0);
    [
        2.0 / w,
        0.0,
        0.0,
        0.0, //
        0.0,
        2.0 / h,
        0.0,
        0.0, //
        0.0,
        0.0,
        1.0,
        0.0, //
        -(x0 + x1) / w,
        -(y0 + y1) / h,
        0.0,
        1.0,
    ]
}

/// Perspective: vertical field of view `fovy` (radians).
#[must_use]
pub(crate) fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / libm::tanf(fovy / 2.0);
    [
        f / aspect,
        0.0,
        0.0,
        0.0, //
        0.0,
        f,
        0.0,
        0.0, //
        0.0,
        0.0,
        far / (near - far),
        -1.0, //
        0.0,
        0.0,
        near * far / (near - far),
        0.0,
    ]
}

/// Orthographic: the box `[l, r] × [b, t]`, depth `near`–`far` in front.
#[must_use]
pub(crate) fn ortho(l: f32, r: f32, b: f32, t: f32, near: f32, far: f32) -> Mat4 {
    [
        2.0 / (r - l),
        0.0,
        0.0,
        0.0, //
        0.0,
        2.0 / (t - b),
        0.0,
        0.0, //
        0.0,
        0.0,
        1.0 / (near - far),
        0.0, //
        -(r + l) / (r - l),
        -(t + b) / (t - b),
        near / (near - far),
        1.0,
    ]
}

/// The view and projection that render face `k` of a cube map seen from
/// `eye` (WebGPU's layers: +x, −x, +y, −y, +z, −z), 90° across: the
/// classic look directions and up vectors, with y flipped, since a WebGPU
/// target's first row is its top, where an OpenGL one's is its bottom.
#[must_use]
pub(crate) fn cube_face(k: usize, eye: [f32; 3], near: f32, far: f32) -> Mat4 {
    let (dir, up) = match k {
        0 => ([1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        1 => ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        2 => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        3 => ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0]),
        4 => ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
        _ => ([0.0, 0.0, -1.0], [0.0, -1.0, 0.0]),
    };
    let target = [eye[0] + dir[0], eye[1] + dir[1], eye[2] + dir[2]];
    let mut p = perspective(core::f32::consts::FRAC_PI_2, 1.0, near, far);
    // y flipped: the second row negated.
    for c in 0..4 {
        p[c * 4 + 1] = -p[c * 4 + 1];
    }
    mul(&p, &look_at(eye, target, up))
}

/// `m` applied to the point `p` (w = 1), divided through.
#[cfg(test)]
#[must_use]
pub(crate) fn project(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let v = [p[0], p[1], p[2], 1.0];
    let o: Vec<f32> = (0..4)
        .map(|r| (0..4).map(|c| m[c * 4 + r] * v[c]).sum())
        .collect();
    [o[0] / o[3], o[1] / o[3], o[2] / o[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_and_the_light_see_the_target() {
        let v = look_at([0.0, 0.0, 100.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let p = mul(&perspective(0.6, 1.5, 10.0, 300.0), &v);
        let c = project(&p, [0.0, 0.0, 0.0]);
        assert!(
            c[0].abs() < 1e-5 && c[1].abs() < 1e-5 && (0.0..1.0).contains(&c[2]),
            "{c:?}"
        );
        // Near and far land on 0 and 1.
        assert!(project(&p, [0.0, 0.0, 90.0])[2].abs() < 1e-5);
        assert!((project(&p, [0.0, 0.0, -200.0])[2] - 1.0).abs() < 1e-4);
        // x to the right stays to the right; y up stays up.
        let r = project(&p, [10.0, 5.0, 0.0]);
        assert!(r[0] > 0.0 && r[1] > 0.0);
        let o = mul(
            &ortho(-50.0, 50.0, -50.0, 50.0, 0.0, 200.0),
            &look_at([0.0, 0.0, 100.0], [0.0; 3], [0.0, 1.0, 0.0]),
        );
        let q = project(&o, [25.0, -25.0, 0.0]);
        assert!(
            (q[0] - 0.5).abs() < 1e-5 && (q[1] + 0.5).abs() < 1e-5 && (q[2] - 0.5).abs() < 1e-5,
            "{q:?}"
        );
    }

    /// WebGPU's (Vulkan's) cube map lookup: the face a direction lands on
    /// and where on it, (s, t) from the face's top left.
    fn lookup(r: [f32; 3]) -> (usize, f32, f32) {
        let (ax, ay, az) = (r[0].abs(), r[1].abs(), r[2].abs());
        let (face, sc, tc, ma) = if ax >= ay && ax >= az {
            if r[0] > 0.0 {
                (0, -r[2], -r[1], ax)
            } else {
                (1, r[2], -r[1], ax)
            }
        } else if ay >= az {
            if r[1] > 0.0 {
                (2, r[0], r[2], ay)
            } else {
                (3, r[0], -r[2], ay)
            }
        } else if r[2] > 0.0 {
            (4, r[0], -r[1], az)
        } else {
            (5, -r[0], -r[1], az)
        };
        (face, (sc / ma + 1.0) / 2.0, (tc / ma + 1.0) / 2.0)
    }

    #[test]
    fn each_cube_face_renders_what_the_lookup_reads_there() {
        let eye = [10.0, -20.0, 30.0];
        for d in [
            [1.0, 0.3, -0.2],
            [-1.0, -0.4, 0.5],
            [0.2, 1.0, 0.7],
            [-0.6, -1.0, 0.1],
            [0.5, -0.3, 1.0],
            [0.4, 0.6, -1.0],
        ] {
            let (k, s, t) = lookup(d);
            let p = project(
                &cube_face(k, eye, 1.0, 1_000.0),
                [
                    eye[0] + d[0] * 50.0,
                    eye[1] + d[1] * 50.0,
                    eye[2] + d[2] * 50.0,
                ],
            );
            // On the target: x right from 0, rows down from the top.
            let (ps, pt) = ((p[0] + 1.0) / 2.0, (1.0 - p[1]) / 2.0);
            assert!(
                (ps - s).abs() < 1e-5 && (pt - t).abs() < 1e-5 && (0.0..1.0).contains(&p[2]),
                "face {k}: rendered at ({ps}, {pt}), read at ({s}, {t})"
            );
        }
    }
}
