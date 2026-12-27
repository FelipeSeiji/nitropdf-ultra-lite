// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draw large opaque baseline JPEGs without materializing an RGB image.
//! Other formats, filters and blending modes use the general renderer.
use tjpgd_rs::{JpegDecoder, PixelFormat, Rect, Scale};

fn coordinates(
    count: usize,
    origin: f32,
    extent: f32,
    scaled: usize,
    decoded: usize,
) -> Vec<isize> {
    (0..count)
        .map(|i| {
            let at = ((i as f32 + 0.5 - origin) / extent * scaled as f32).floor();
            if at < 0.0 {
                -1
            } else if at >= scaled as f32 {
                decoded as isize
            } else {
                (at as usize * decoded / scaled) as isize
            }
        })
        .collect()
}

pub(super) fn paint(
    data: &[u8],
    source: [usize; 2],
    scaled: [usize; 2],
    dest: &mut [u32],
    stride: usize,
    rect: [f32; 4],
) -> bool {
    let [w, h] = source;
    let [x, y, dw, dh] = rect;
    if !dw.is_finite()
        || !dh.is_finite()
        || dw <= 0.0
        || dh <= 0.0
        || !x.is_finite()
        || !y.is_finite()
        || stride == 0
    {
        return false;
    }
    // Require conventional JFIF YCbCr. Leave Adobe transforms and unusual headers to jpeg-decoder.
    if data.get(..11) != Some(&b"\xff\xd8\xff\xe0\x00\x10JFIF\0"[..]) {
        return false;
    }
    let mut pool = [0u8; 16384];
    let Ok(mut decoder) = JpegDecoder::new(&mut pool[..], data) else {
        return false;
    };
    if decoder.width() as usize != w || decoder.height() as usize != h {
        return false;
    }
    let xs = coordinates(stride, x, dw, scaled[0], w);
    let ys = coordinates(dest.len() / stride, y, dh, scaled[1], h);
    let mut written = 0usize;
    let area = xs.iter().filter(|&&i| (0..w as isize).contains(&i)).count()
        * ys.iter().filter(|&&i| (0..h as isize).contains(&i)).count();
    if area == 0 {
        return true;
    }
    let result = decoder.decode(
        Scale::None,
        PixelFormat::RGB888,
        &mut |bytes: &[u8], r: &Rect| {
            let left = r.left as isize;
            let top = r.top as isize;
            let width = r.right as usize + 1 - r.left as usize;
            let y0 = ys.partition_point(|&v| v < top);
            let y1 = ys.partition_point(|&v| v <= r.bottom as isize);
            if y0 == y1 {
                return true;
            }
            let x0 = xs.partition_point(|&v| v < left);
            let x1 = xs.partition_point(|&v| v <= r.right as isize);
            if bytes.len() < width * (r.bottom as usize + 1 - r.top as usize) * 3 {
                return false;
            }
            for j in y0..y1 {
                let src = (ys[j] - top) as usize * width;
                let row = &mut dest[j * stride..(j + 1) * stride];
                for i in x0..x1 {
                    let k = (src + (xs[i] - left) as usize) * 3;
                    row[i] = u32::from_be_bytes([255, bytes[k], bytes[k + 1], bytes[k + 2]]);
                }
            }
            written += (y1 - y0) * (x1 - x0);
            true
        },
    );
    result.is_ok() && written == area
}
