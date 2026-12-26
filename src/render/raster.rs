// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
extern "C" {
    fn jpx(src: *const u8, len: usize, dst: *mut u8, w: u32, h: u32) -> i32;
    fn fax(
        src: *const u8,
        len: usize,
        dst: *mut u8,
        w: u32,
        h: u32,
        k: i32,
        align: i32,
        eol: i32,
    ) -> i32;
}
fn packed(row: &[u8], x: usize, bits: usize) -> Option<usize> {
    Some((*row.get(x * bits / 8)? as usize >> (8 - bits - x * bits % 8)) & ((1 << bits) - 1))
}
pub(super) fn normalize(
    doc: &Doc,
    d: &Dict,
    src: Vec<u8>,
    w: usize,
    h: usize,
) -> Option<lopdf::Stream> {
    if w == 0 || h == 0 || w > 50000 || h > 50000 || w * h > 32 << 20 {
        return None;
    }
    let f = get(doc, d, b"Filter")
        .and_then(|o| o.as_name().ok())
        .unwrap_or_default();
    let bits = get(doc, d, b"BitsPerComponent").and_then(num).unwrap_or(8.) as usize;
    let cs = get(doc, d, b"ColorSpace");
    let space = cs.and_then(|o| o.as_name().ok()).unwrap_or_default();
    let inverse = get(doc, d, b"Decode")
        .and_then(|o| o.as_array().ok())
        .and_then(|a| a.first())
        .and_then(num)
        == Some(1.);
    let mut rgb = Vec::with_capacity(w * h * 3);
    if f == b"JPXDecode" {
        rgb.resize(w * h * 3, 0);
        if unsafe {
            jpx(
                src.as_ptr(),
                src.len(),
                rgb.as_mut_ptr(),
                w as u32,
                h as u32,
            )
        } == 0
        {
            return None;
        }
    } else if space == b"DeviceCMYK" {
        let data = if f == b"DCTDecode" {
            let mut dec = jpeg_decoder::Decoder::new(src.as_slice());
            dec.set_max_decoding_buffer_size(128 << 20);
            dec.read_info().ok()?;
            let info = dec.info()?;
            if info.width as usize != w
                || info.height as usize != h
                || info.pixel_format.pixel_bytes() != 4
            {
                return None;
            }
            dec.decode().ok()?
        } else {
            lopdf::Stream::new(d.clone(), src)
                .get_plain_content()
                .ok()?
        };
        if data.len() != w * h * 4 {
            return None;
        }
        for p in data.chunks_exact(4) {
            for i in 0..3 {
                rgb.push(((255 - p[i] as u16) * (255 - p[3] as u16) / 255) as u8)
            }
        }
    } else {
        if !matches!(bits, 1 | 2 | 4 | 8) {
            return None;
        }
        let stride = (w * bits).div_ceil(8);
        let mut invert = inverse;
        let data = if f == b"CCITTFaxDecode" {
            if bits != 1 {
                return None;
            }
            let params = get(doc, d, b"DecodeParms").and_then(|o| o.as_dict().ok());
            let param = |key: &[u8]| get(doc, params?, key);
            let k = param(b"K").and_then(num).unwrap_or(0.) as i32;
            let flag = |k: &[u8]| param(k).and_then(|o| o.as_bool().ok()).unwrap_or(false);
            let mut raw = vec![0; stride * h];
            if unsafe {
                fax(
                    src.as_ptr(),
                    src.len(),
                    raw.as_mut_ptr(),
                    w as u32,
                    h as u32,
                    k,
                    flag(b"EncodedByteAlign") as i32,
                    flag(b"EndOfLine") as i32,
                )
            } == 0
            {
                return None;
            }
            invert ^= !flag(b"BlackIs1");
            raw
        } else {
            lopdf::Stream::new(d.clone(), src)
                .get_plain_content()
                .ok()?
        };
        let palette = if let Some(a) = cs.and_then(|o| o.as_array().ok()) {
            if a.first()?.as_name().ok()? != b"Indexed" || a.get(1)?.as_name().ok()? != b"DeviceRGB"
            {
                return None;
            }
            let v = doc.dereference(a.get(3)?).ok()?.1;
            Some(if let Ok(s) = v.as_str() {
                s.to_vec()
            } else {
                v.as_stream().ok()?.get_plain_content().ok()?
            })
        } else {
            if space != b"DeviceGray" {
                return None;
            }
            None
        };
        for row in data.get(..h * stride)?.chunks_exact(stride) {
            for x in 0..w {
                let i = packed(row, x, bits)?;
                if let Some(p) = &palette {
                    rgb.extend_from_slice(p.get(i * 3..i * 3 + 3)?)
                } else {
                    let y = (255 * i / ((1 << bits) - 1)) as u8;
                    rgb.extend([if invert { 255 - y } else { y }; 3])
                }
            }
        }
    }
    let mut dict = d.clone();
    for k in [b"Filter".as_slice(), b"DecodeParms", b"Decode"] {
        dict.remove(k);
    }
    dict.set("ColorSpace", "DeviceRGB");
    dict.set("BitsPerComponent", 8);
    Some(lopdf::Stream::new(dict, rgb))
}
#[test]
fn bit_order() {
    assert_eq!(packed(&[128], 0, 1), Some(1));
    assert_eq!(packed(&[128], 7, 1), Some(0));
}
#[test]
fn nibble() {
    assert_eq!(packed(&[0xa1], 1, 4), Some(1));
}
