// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
fn radial(x: f32, y: f32, r: f32, dx: f32, dy: f32, dr: f32) -> Option<f32> {
    let a = dx * dx + dy * dy - dr * dr;
    let b = x * dx + y * dy + r * dr;
    let c = x * x + y * y - r * r;
    if a.abs() < 1e-7 {
        return (b.abs() > 1e-7).then_some(c / (2. * b));
    }
    let disc = b * b - a * c;
    if disc < 0. {
        return None;
    }
    let t = b / a;
    let s = disc.sqrt() / a.abs();
    [t + s, t - s].into_iter().find(|v| r + v * dr >= 0.)
}
pub(super) fn draw(
    cv: &mut Canvas<'_>,
    doc: &Doc,
    d: &Dict,
    m: [f32; 6],
    coverage: Option<&[u8]>,
    opacity: f64,
) -> Option<()> {
    let arr = |d: &Dict, k: &[u8]| {
        get(doc, d, k)?
            .as_array()
            .ok()?
            .iter()
            .map(num)
            .collect::<Option<Vec<_>>>()
    };
    let coords = arr(d, b"Coords")?;
    let kind = num(get(doc, d, b"ShadingType")?)? as u8;
    let (x, y, r, dx, dy, dr) = match (kind, coords.as_slice()) {
        (2, [x, y, u, v]) => (*x, *y, 0., u - x, v - y, 0.),
        (3, [x, y, r, u, v, s]) => (*x, *y, *r, u - x, v - y, s - r),
        _ => return None,
    };
    let func = get(doc, d, b"Function")?.as_dict().ok()?;
    if num(get(doc, func, b"FunctionType")?)? != 2. {
        return None;
    }
    let exp = num(get(doc, func, b"N")?)?;
    let lo = arr(func, b"C0")?;
    let hi = arr(func, b"C1")?;
    if lo.len() != 3 || hi.len() != 3 {
        return None;
    }
    let ext = |i: usize| {
        get(doc, d, b"Extend")
            .and_then(|o| o.as_array().ok())
            .and_then(|a| a.get(i))
            .and_then(|o| o.as_bool().ok())
            .unwrap_or(false)
    };
    let (before, after) = (ext(0), ext(1));
    let [a, b, c, e, u, v] = m;
    let det = a * e - b * c;
    if det.abs() < 1e-8 {
        return None;
    }
    for j in 0..cv.h {
        let q = (cv.y - j as f32 - 0.5) / cv.s - v;
        for i in 0..cv.w {
            let p = (cv.x + i as f32 + 0.5) / cv.s - u;
            let (xx, yy) = ((e * p - c * q) / det - x, (a * q - b * p) / det - y);
            let t = if kind == 2 {
                (xx * dx + yy * dy) / (dx * dx + dy * dy)
            } else {
                let Some(t) = radial(xx, yy, r, dx, dy, dr) else {
                    continue;
                };
                t
            };
            if (t < 0. && !before) || (t > 1. && !after) {
                continue;
            }
            let t = t.clamp(0., 1.).powf(exp);
            let k = j * cv.w + i;
            let alpha = coverage.map_or(1., |v| v[k] as f32 / 255.) * opacity as f32;
            let mut rgb = 0xff000000;
            for ch in 0..3 {
                let shift = 16 - 8 * ch;
                let val = 255. * (lo[ch] + (hi[ch] - lo[ch]) * t);
                rgb |= (((cv.out[k] >> shift & 255) as f32 * (1. - alpha) + val * alpha) as u8
                    as u32)
                    << shift;
            }
            cv.out[k] = rgb
        }
    }
    Some(())
}
#[test]
fn circle() {
    assert_eq!(radial(3., 4., 0., 0., 0., 10.), Some(0.5))
}
#[test]
fn outside() {
    assert_eq!(radial(0., 8., 1., 1., 0., 0.), None)
}
