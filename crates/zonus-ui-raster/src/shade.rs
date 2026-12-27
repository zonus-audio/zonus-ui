//! The shape shader of `zonus-ui-wgpu` (`shapes.rs`), function for function, on the CPU: a
//! signed distance per pixel, its coverage over one physical pixel, premultiplied colours.

/// A premultiplied colour, 0..1 a channel.
pub type Rgba = [f32; 4];

/// Signed distance from `p` to the rounded rectangle `rect` (x, y, w, h), radii clockwise from the
/// top left; negative inside. In logical pixels.
pub fn sd_box(p: [f32; 2], rect: [f32; 4], r: [f32; 4]) -> f32 {
    let half = [rect[2] * 0.5, rect[3] * 0.5];
    let q0 = [p[0] - (rect[0] + half[0]), p[1] - (rect[1] + half[1])];
    // y grows downwards: q0.y < 0 is the top half.
    let radius = if q0[1] < 0.0 {
        if q0[0] > 0.0 { r[1] } else { r[0] }
    } else if q0[0] > 0.0 {
        r[2]
    } else {
        r[3]
    };
    let radius = radius.min(half[0].min(half[1]));
    let q = [
        q0[0].abs() - half[0] + radius,
        q0[1].abs() - half[1] + radius,
    ];
    let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
    q[0].max(q[1]).min(0.0) + outside - radius
}

/// Signed distance from `p` to the segment a..b, less `half`: a capsule.
pub fn sd_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2], half: f32) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6))
        .clamp(0.0, 1.0);
    ((ap[0] - ab[0] * t).powi(2) + (ap[1] - ab[1] * t).powi(2)).sqrt() - half
}

/// How much of a physical pixel a distance covers: crisp on the pixel grid, smooth elsewhere.
pub fn coverage(d: f32, scale: f32) -> f32 {
    (0.5 - d * scale).clamp(0.0, 1.0)
}

/// 0xRRGGBBAA, straight alpha, as 0..1 channels.
pub fn colour(c: u32) -> Rgba {
    [
        ((c >> 24) & 0xff) as f32 / 255.0,
        ((c >> 16) & 0xff) as f32 / 255.0,
        ((c >> 8) & 0xff) as f32 / 255.0,
        (c & 0xff) as f32 / 255.0,
    ]
}

pub fn premultiply(c: Rgba) -> Rgba {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

pub fn scaled(c: Rgba, k: f32) -> Rgba {
    [c[0] * k, c[1] * k, c[2] * k, c[3] * k]
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// Abramowitz and Stegun 7.1.26; error below 1.5e-7.
pub fn erf(x: f32) -> f32 {
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let y = 1.0
        - (((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_8) * t - 0.284_496_74) * t
            + 0.254_829_6)
            * t
            * (-a * a).exp();
    y.copysign(x)
}

/// `src` over `dst`, both premultiplied: the blend state of the GPU's pipeline.
pub fn over(dst: &mut Rgba, src: Rgba) {
    let k = 1.0 - src[3];
    for i in 0..4 {
        dst[i] = src[i] + dst[i] * k;
    }
}
