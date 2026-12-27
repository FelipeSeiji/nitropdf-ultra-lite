// SPDX-License-Identifier: AGPL-3.0-or-later
use super::{jp::*, tif::Tiff};
use std::{
    ffi::CString,
    fs::File,
    io::{Seek, Write},
    os::fd::{AsRawFd, FromRawFd},
    ptr::null_mut,
    slice,
};

pub(crate) unsafe fn encode(fd: i32, rgb: *const u8, w: i32, h: i32, jpg: i32) -> i32 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let fd = libc::dup(fd);
    if fd < 0 {
        return 0;
    }
    let mut f = File::from_raw_fd(fd);
    let bytes = slice::from_raw_parts(rgb, w as usize * h as usize * 3);
    if jpg != 0 {
        let (Ok(w), Ok(h)) = (w.try_into(), h.try_into()) else {
            return 0;
        };
        jpeg_encoder::Encoder::new(&mut f, 92)
            .encode(bytes, w, h, jpeg_encoder::ColorType::Rgb)
            .is_ok() as i32
    } else {
        let mut enc = png::Encoder::new(&mut f, w as _, h as _);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let Ok(mut writer) = enc.write_header() else {
            return 0;
        };
        (writer.write_image_data(bytes).is_ok() && writer.finish().is_ok()) as i32
    }
}
/// Return the decoder's own allocation. The caller needs one RGB or grayscale raster.
pub(crate) fn decode_jpeg(src: &[u8], w: u32, h: u32, c: u32, f: u32) -> Option<Vec<u8>> {
    if !(1..=8).contains(&f) || !matches!(c, 1 | 3) || w == 0 || h == 0 || w > 65535 || h > 65535 {
        return None;
    }
    let mut dec = jpeg_decoder::Decoder::new(src);
    dec.set_max_decoding_buffer_size(256 << 20);
    dec.read_info().ok()?;
    let info = dec.info()?;
    if info.width as u32 != w
        || info.height as u32 != h
        || info.pixel_format.pixel_bytes() != c as usize
    {
        return None;
    }
    let (tw, th) = ((w * f).div_ceil(8) as usize, (h * f).div_ceil(8) as usize);
    let (a, b) = dec.scale(tw as _, th as _).ok()?;
    let (a, b, c) = (a as usize, b as usize, c as usize);
    let mut data = dec.decode().ok()?;
    drop(dec);
    if data.len() != a * b * c || a * b == 0 || tw * th * c > 128 << 20 {
        return None;
    }
    if (tw, th) == (a, b) {
        return Some(data);
    }
    // When both axes shrink, every source pixel lies at or beyond its destination.
    // Forward compaction therefore cannot overwrite an unread sample.
    if a >= tw && b >= th {
        for y in 0..th {
            for x in 0..tw {
                let k = ((y * b / th) * a + x * a / tw) * c;
                data.copy_within(k..k + c, (y * tw + x) * c);
            }
        }
        data.truncate(tw * th * c);
        data.shrink_to_fit();
        return Some(data);
    }
    // Rounding on narrow images can leave an axis smaller than requested.
    let mut out = vec![0; tw * th * c];
    for (y, row) in out.chunks_exact_mut(tw * c).enumerate() {
        for (x, p) in row.chunks_exact_mut(c).enumerate() {
            let k = ((y * b / th) * a + x * a / tw) * c;
            p.copy_from_slice(&data[k..k + c])
        }
    }
    Some(out)
}
fn ram() -> Option<File> {
    unsafe {
        let fd = libc::memfd_create(c"nitro".as_ptr(), libc::MFD_CLOEXEC);
        (fd >= 0).then(|| File::from_raw_fd(fd))
    }
}
pub(crate) unsafe fn jpx(src: *const u8, len: usize, out: *mut u8, w: u32, h: u32) -> i32 {
    let Ok(api) = OpenJpeg::new("libopenjp2.so.7") else {
        return 0;
    };
    let Some(mut fd) = ram() else { return 0 };
    if len < 4 || fd.write_all(slice::from_raw_parts(src, len)).is_err() {
        return 0;
    }
    let path = CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap();
    let stream = api.opj_stream_create_default_file_stream(path.as_ptr(), 1);
    if stream.is_null() {
        return 0;
    }
    let codec = api.opj_create_decompress(if *src == 255 {
        OPJ_CODEC_J2K
    } else {
        OPJ_CODEC_JP2
    });
    let mut params = std::mem::zeroed();
    api.opj_set_default_decoder_parameters(&mut params);
    let mut image = null_mut();
    let ok = (|| {
        if codec.is_null()
            || api.opj_setup_decoder(codec, &mut params) == 0
            || api.opj_read_header(stream, codec, &mut image) == 0
            || image.is_null()
        {
            return false;
        }
        let n = (*image).numcomps as usize;
        if !matches!(n, 1 | 3) || (*image).comps.is_null() {
            return false;
        }
        for i in 0..n {
            let a = &*(*image).comps.add(i);
            if a.w != w || a.h != h || a.prec != 8 || a.sgnd != 0 {
                return false;
            }
        }
        if api.opj_decode(codec, stream, image) == 0 || api.opj_end_decompress(codec, stream) == 0 {
            return false;
        }
        for k in 0..3 {
            let a = &*(*image).comps.add(k % n);
            if a.data.is_null() || a.w != w || a.h != h {
                return false;
            }
            for j in 0..w as usize * h as usize {
                *out.add(j * 3 + k) = *a.data.add(j) as u8
            }
        }
        true
    })();
    if !image.is_null() {
        api.opj_image_destroy(image)
    }
    if !codec.is_null() {
        api.opj_destroy_codec(codec)
    }
    api.opj_stream_destroy(stream);
    ok as _
}
pub(crate) unsafe fn fax(
    src: *const u8,
    len: usize,
    out: *mut u8,
    w: u32,
    h: u32,
    k: i32,
    align: i32,
    eol: i32,
) -> i32 {
    let Ok(api) = Tiff::new("libtiff.so.6") else {
        return 0;
    };
    let Some(mut f) = ram() else { return 0 };
    let t = api.TIFFFdOpen(f.as_raw_fd(), c"nitro".as_ptr(), c"w".as_ptr());
    if t.is_null() {
        return 0;
    }
    let compression = if k < 0 {
        4
    } else if k == 0 && eol == 0 {
        2
    } else {
        3
    };
    let set = api.TIFFSetField;
    // TIFF image width, length, rows per strip, bits per sample, white-is-zero and compression.
    let mut ok = set(t, 256, w) != 0
        && set(t, 257, h) != 0
        && set(t, 278, h) != 0
        && set(t, 258, 1) != 0
        && set(t, 262, 0) != 0
        && set(t, 259, compression) != 0;
    if compression == 3 {
        ok &= set(t, 292, (k > 0) as u32 | if align != 0 { 4 } else { 0 }) != 0
    }
    ok = ok
        && api.TIFFWriteRawStrip(t, 0, src.cast_mut().cast(), len as i64) == len as i64
        && api.TIFFWriteDirectory(t) != 0;
    api.TIFFCleanup(t);
    if !ok || f.rewind().is_err() {
        return 0;
    }
    let t = api.TIFFFdOpen(f.as_raw_fd(), c"nitro".as_ptr(), c"r".as_ptr());
    if t.is_null() {
        return 0;
    }
    let size = w.div_ceil(8) as i64 * h as i64;
    let read = api.TIFFReadEncodedStrip(t, 0, out.cast(), size);
    api.TIFFCleanup(t);
    (read == size) as _
}
