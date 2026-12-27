// SPDX-License-Identifier: AGPL-3.0-or-later
#[path = "blocks.rs"]
mod blocks;
#[path = "gradient.rs"]
mod gradient;
#[path = "raster.rs"]
mod raster;
use crate::cache::Cache;
use lopdf::{content::Content, Dictionary as Dict, Document as Doc, Object as O, ObjectId as Id};
use std::{cell::RefCell, rc::Rc};
use std::{collections::HashMap as Map, ffi::CString, io::Read};

use crate::platform::{
    ft::{FT_Done_Face, FT_Face as Face},
    glyph, newface,
};
fn num(o: &O) -> Option<f32> {
    o.as_float().ok().filter(|v| v.is_finite())
}
fn get<'a>(doc: &'a Doc, d: &'a Dict, k: &[u8]) -> Option<&'a O> {
    d.get_deref(k, doc).ok()
}
pub(crate) fn inherited<'a>(doc: &'a Doc, id: Id, key: &[u8]) -> Option<&'a O> {
    let mut d = doc.get_dictionary(id).ok()?;
    for _ in 0..64 {
        if let Some(o) = get(doc, d, key) {
            return Some(o);
        }
        d = get(doc, d, b"Parent")?.as_dict().ok()?;
    }
    None
}
type Glyph = ([i32; 6], Vec<u8>);
struct Font {
    glyphs: RefCell<Cache<(u16, i32), Glyph>>,

    face: Face,
    _bytes: Vec<u8>,
    names: Map<u8, CString>,
    widths: Map<u16, f32>,
    cid: bool,
    gids: Vec<u8>,
    default_width: f32,
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            FT_Done_Face(self.face);
        }
    }
}
impl Font {
    fn read(doc: &Doc, d: &Dict) -> Option<Self> {
        let cid = get(doc, d, b"Subtype")?.as_name().ok()? == b"Type0";
        if cid && get(doc, d, b"Encoding")?.as_name().ok()? != b"Identity-H" {
            return None;
        }
        let d = if cid {
            doc.dereference(get(doc, d, b"DescendantFonts")?.as_array().ok()?.first()?)
                .ok()?
                .1
                .as_dict()
                .ok()?
        } else {
            d
        };
        let default_width = get(doc, d, b"DW").and_then(num).unwrap_or(1000.) / 1000.;
        let gids = get(doc, d, b"CIDToGIDMap")
            .and_then(|o| o.as_stream().ok())
            .and_then(|st| st.get_plain_content().ok())
            .unwrap_or_default();
        let mut names = Map::new();
        let mut widths = Map::new();
        if let Some(arr) = get(doc, d, b"Encoding")
            .and_then(|o| o.as_dict().ok())
            .and_then(|d| get(doc, d, b"Differences"))
            .and_then(|o| o.as_array().ok())
        {
            let mut i = 0;
            for o in arr {
                if let Ok(v) = o.as_i64() {
                    i = v
                } else if let Ok(v) = o.as_name() {
                    names.insert(i as u8, CString::new(v).ok()?);
                    i = i.saturating_add(1)
                }
            }
        }
        let first = get(doc, d, b"FirstChar").and_then(num).unwrap_or(0.) as usize;
        if let Some(arr) = get(doc, d, b"Widths").and_then(|o| o.as_array().ok()) {
            for (i, o) in arr.iter().take(256).enumerate() {
                widths.insert(first.saturating_add(i) as u16, num(o)? / 1000.);
            }
        }
        if let Some(arr) = get(doc, d, b"W").and_then(|o| o.as_array().ok()) {
            let mut it = arr.iter();
            let mut budget = 131072usize;
            while let Some(start) = it.next() {
                let first = u16::try_from(start.as_i64().ok()?).ok()?;
                let o = it.next()?;
                if let Ok(ws) = o.as_array() {
                    for (i, w) in ws.iter().enumerate() {
                        budget = budget.checked_sub(1)?;
                        widths.insert(first.checked_add(u16::try_from(i).ok()?)?, num(w)? / 1000.);
                    }
                } else {
                    let last = u16::try_from(o.as_i64().ok()?).ok()?;
                    let w = num(it.next()?)? / 1000.;
                    for c in first..=last {
                        budget = budget.checked_sub(1)?;
                        widths.insert(c, w);
                    }
                }
            }
        }
        let bytes = if let Some(st) = get(doc, d, b"FontDescriptor")
            .and_then(|o| o.as_dict().ok())
            .and_then(|dd| {
                [b"FontFile".as_slice(), b"FontFile2", b"FontFile3"]
                    .iter()
                    .find_map(|k| get(doc, dd, k))
            })
            .and_then(|o| o.as_stream().ok())
        {
            st.get_plain_content().ok()?
        } else {
            let base = std::str::from_utf8(get(doc, d, b"BaseFont")?.as_name().ok()?).ok()?;
            let family = if base.contains("Times") {
                "NimbusRoman"
            } else if base.contains("Courier") {
                "NimbusMonoPS"
            } else {
                "NimbusSans"
            };
            let style = match (
                base.contains("Bold"),
                base.contains("Italic") || base.contains("Oblique"),
            ) {
                (true, true) => "BoldItalic",
                (true, false) => "Bold",
                (_, true) => "Italic",
                _ => "Regular",
            };
            std::fs::read(format!(
                "/usr/share/fonts/opentype/urw-base35/{family}-{style}.otf"
            ))
            .ok()?
        };
        let face = unsafe { newface(bytes.as_ptr(), bytes.len() as i64) };
        if face.is_null() {
            return None;
        }
        Some(Font {
            glyphs: RefCell::new(Cache::new(48 * 1024)),
            face,
            _bytes: bytes,
            names,
            widths,
            cid,
            gids,
            default_width,
        })
    }
}
pub struct Pdf {
    pub doc: std::sync::Arc<Doc>,
    pub images: Option<crate::lazy::Images>,
    resources: Dict,
    pub rotation: i32,
    pub protected: bool,
    pub pages: Vec<Id>,
    pub id: Id,
    pub top: f32,
    jpeg: Rc<crate::cache::Images>,
    faces: Rc<RefCell<Cache<Id, Font>>>,
    flate: Rc<RefCell<Option<Flate>>>,
    pub left: f32,
    ops: Vec<crate::expand::Command>,
    fonts: std::cell::OnceCell<Map<Vec<u8>, Rc<Font>>>,
}
struct Flate {
    id: Id,
    decoder: flate2::read::ZlibDecoder<std::io::Cursor<Vec<u8>>>,
    next: usize,
    row: Vec<u8>,
}
struct Canvas<'a> {
    out: &'a mut [u32],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    s: f32,
}
// Image rows are sampled in ascending order, including during partial redraws.
enum MaskRows<'a> {
    Plain(std::borrow::Cow<'a, [u8]>),
    Flate {
        decoder: Box<flate2::read::ZlibDecoder<&'a [u8]>>,
        row: Vec<u8>,
        next: usize,
    },
}

impl<'a> MaskRows<'a> {
    fn new(st: &'a lopdf::Stream, w: usize, h: usize) -> Option<Self> {
        let filters = st.filters().unwrap_or_default();
        if filters.as_slice() == [b"FlateDecode".as_slice()] && !st.dict.has(b"DecodeParms") {
            return Some(Self::Flate {
                decoder: Box::new(flate2::read::ZlibDecoder::new(st.content.as_slice())),
                row: vec![0; w],
                next: 0,
            });
        }
        let data = if filters.is_empty() {
            std::borrow::Cow::Borrowed(st.content.as_slice())
        } else {
            std::borrow::Cow::Owned(st.get_plain_content().ok()?)
        };
        (data.len() == w * h).then_some(Self::Plain(data))
    }

    fn line(&mut self, y: usize, w: usize) -> Option<&[u8]> {
        match self {
            Self::Plain(data) => data.get(y * w..(y + 1) * w),
            Self::Flate { decoder, row, next } => {
                while *next <= y {
                    decoder.read_exact(row).ok()?;
                    *next += 1;
                }
                Some(row)
            }
        }
    }
}

impl Canvas<'_> {
    fn point(&self, a: f32, b: f32) -> (f32, f32) {
        (a * self.s - self.x, self.y - b * self.s)
    }
    fn text(
        &mut self,
        f: &Font,
        c: u16,
        sz: f32,
        x: f32,
        y: f32,
        color: u32,
        metrics: bool,
        mat: [f32; 4],
        coverage: Option<&[u8]>,
        alpha: f64,
        mut clip: Option<&mut [u8]>,
    ) -> Option<f32> {
        let (px, py) = self.point(x, y);
        let scale = sz * self.s;
        let advance = f
            .widths
            .get(&c)
            .copied()
            .or(f.cid.then_some(f.default_width))
            .map(|v| v * sz);
        if metrics && advance.is_some() {
            return advance;
        }
        if advance.is_some()
            && (py < -scale * 2.
                || py > self.h as f32 + scale * 2.
                || px < -scale * 3.
                || px > self.w as f32 + scale * 2.)
        {
            return advance;
        }
        let size = (scale * 64.).clamp(1., 131072.) as i32;
        let key = (c, if metrics { -size } else { size });
        let cached = f.glyphs.borrow_mut().get(&key);
        let glyph_data = if let Some(hit) = cached {
            hit
        } else {
            let mut m = [0; 6];
            let mut p = std::ptr::null();
            let name = f
                .names
                .get(&(c as u8))
                .map_or(std::ptr::null(), |v| v.as_ptr());
            if unsafe {
                glyph(
                    f.face,
                    if f.cid {
                        let i = 2 * c as usize;
                        let gid = if f.gids.is_empty() {
                            c
                        } else {
                            u16::from_be_bytes(f.gids.get(i..i + 2)?.try_into().ok()?)
                        };
                        -1 - gid as i32
                    } else {
                        c as i32
                    },
                    name,
                    if metrics { -size } else { size },
                    m.as_mut_ptr(),
                    &mut p,
                )
            } == 0
            {
                return None;
            }

            let len = (m[3] as usize).checked_mul(m[4] as usize)?;
            let bitmap = if len == 0 {
                vec![]
            } else {
                if p.is_null() || len > 32 << 20 {
                    return None;
                }
                unsafe { std::slice::from_raw_parts(p, len) }.to_vec()
            };
            let v = Rc::new((m, bitmap));
            f.glyphs.borrow_mut().insert(key, v.clone(), len + 32);
            v
        };
        let m = glyph_data.0;
        if metrics {
            return Some(m[5] as f32 / 64. / self.s);
        }
        let [l, t, w, h, stride, adv] = m;
        let [a, b, c, d] = mat;
        let ox = (px.round() as i32).saturating_add(l);
        let oy = (py.round() as i32).saturating_sub(t);
        for j in 0..h {
            let plain = mat == [1., 0., 0., 1.];
            let row = oy.saturating_add(j) as usize;
            if plain && row >= self.h {
                continue;
            }
            for i in 0..w {
                let (xx, yy) = if plain {
                    (ox.saturating_add(i) as usize, row)
                } else {
                    let (u, v) = ((l + i) as f32, (t - j) as f32);
                    (
                        (px + a * u + c * v).round() as i32 as usize,
                        (py - b * u - d * v).round() as i32 as usize,
                    )
                };
                if xx >= self.w || yy >= self.h {
                    continue;
                }
                let a = glyph_data.1[j as usize * stride as usize + i as usize] as u32;
                if let Some(mask) = clip.as_deref_mut() {
                    let pixel = &mut mask[yy * self.w + xx];
                    *pixel = (*pixel).max(a as u8)
                }
                let a = if alpha == 1. && coverage.is_none() {
                    a
                } else {
                    (alpha.clamp(0., 1.) * a as f64) as u32
                        * coverage.map_or(255, |v| v[yy * self.w + xx] as u32)
                        / 255
                };
                let dst = &mut self.out[yy * self.w + xx];
                if a == 0 {
                    continue;
                }
                if a == 255 {
                    *dst = 0xff000000 | color;
                    continue;
                }
                let mut rgb = 0;
                for shift in [0, 8, 16] {
                    rgb |= ((((color >> shift) & 255) * a
                        + ((*dst >> shift) & 255) * (255 - a)
                        + 127)
                        / 255)
                        << shift;
                }
                *dst = rgb | 0xff000000;
            }
        }
        Some(advance.unwrap_or(adv as f32 / 64. / self.s))
    }
    fn image(
        &mut self,
        doc: &Doc,
        st: &lopdf::Stream,
        m: [f32; 6],
        index: Option<&crate::lazy::Images>,
        id: Option<Id>,
        cache: &crate::cache::Images,
        flate: &RefCell<Option<Flate>>,
        coverage: Option<&[u8]>,
        opacity: f64,
        ink: u32,
    ) -> Option<()> {
        let d = &st.dict;
        let mut iw = num(get(doc, d, b"Width")?)? as usize;
        let mut ih = num(get(doc, d, b"Height")?)? as usize;
        let stencil = get(doc, d, b"ImageMask")
            .and_then(|v| v.as_bool().ok())
            .unwrap_or(false);
        let space = get(doc, d, b"ColorSpace").and_then(|v| v.as_name().ok());
        if !matches!(space, Some(b"DeviceRGB" | b"DeviceGray"))
            || get(doc, d, b"BitsPerComponent").and_then(num) != Some(8.)
            || d.has(b"Decode")
            || matches!(
                get(doc, d, b"Filter").and_then(|v| v.as_name().ok()),
                Some(b"JPXDecode" | b"CCITTFaxDecode")
            )
        {
            let src = if let (Some(idx), Some(id)) = (index, id) {
                if let Some(mut f) = idx.open(id).ok()? {
                    let mut v = vec![];
                    f.read_to_end(&mut v).ok()?;
                    v
                } else {
                    st.content.clone()
                }
            } else {
                st.content.clone()
            };
            let normalized = if stencil {
                let mut dict = d.clone();
                dict.set("ColorSpace", "DeviceGray");
                dict.set("BitsPerComponent", 1);
                raster::normalize(doc, &dict, src, iw, ih)?
            } else {
                raster::normalize(doc, d, src, iw, ih)?
            };
            return self.image(
                doc,
                &normalized,
                m,
                None,
                None,
                cache,
                flate,
                coverage,
                opacity,
                ink,
            );
        }
        let channels = match get(doc, d, b"ColorSpace")?.as_name().ok()? {
            b"DeviceRGB" => 3,
            b"DeviceGray" => 1,
            _ => return None,
        };
        if iw == 0
            || ih == 0
            || iw > 50000
            || ih > 50000
            || num(get(doc, d, b"BitsPerComponent")?)? != 8.
        {
            return None;
        }
        let [a, b, c, e, u, v] = m;
        if b != 0. || c != 0. || a <= 0. || e <= 0. {
            return None;
        }
        let (x, y) = self.point(u, v + e);
        let (dw, dh) = (a * self.s, e * self.s);
        if x >= self.w as f32 || y >= self.h as f32 || x + dw <= 0. || y + dh <= 0. {
            return Some(());
        }
        let input: Box<dyn Read + '_> = if let (Some(index), Some(id)) = (index, id) {
            if let Some(stream) = index.open(id).ok()? {
                Box::new(std::io::BufReader::with_capacity(32768, stream))
            } else {
                Box::new(st.content.as_slice())
            }
        } else {
            Box::new(st.content.as_slice())
        };
        let filter = get(doc, d, b"Filter")
            .map(|o| o.as_name().unwrap_or(b"?"))
            .unwrap_or(b"");
        let smooth = std::env::var("NITRO_INTERPOLATE").map_or_else(
            |_| {
                get(doc, d, b"Interpolate")
                    .and_then(|v| v.as_bool().ok())
                    .unwrap_or(false)
            },
            |v| v == "1",
        );
        let mut state = flate.borrow_mut();
        let mut resume = None;
        if filter == b"FlateDecode"
            && !d.has(b"DecodeParms")
            && !st.content.is_empty()
            && st.content.len() <= 512 * 1024
        {
            if let Some(id) = id {
                let first = ((0.5 - y) / (e * self.s) * ih as f32).max(0.) as usize;
                if state
                    .as_ref()
                    .is_none_or(|f| f.id != id || f.next > first + 1)
                {
                    *state = Some(Flate {
                        id,
                        decoder: flate2::read::ZlibDecoder::new(std::io::Cursor::new(
                            st.content.clone(),
                        )),
                        next: 0,
                        row: vec![0; iw * channels],
                    });
                }
                resume = state.as_mut();
            }
        }
        let cached;
        let mut src: Box<dyn Read> = match filter {
            b"FlateDecode" => {
                if d.has(b"DecodeParms") {
                    Box::new(std::io::Cursor::new(st.decompressed_content().ok()?))
                } else {
                    Box::new(flate2::read::ZlibDecoder::new(input))
                }
            }
            b"DCTDecode" => {
                let (ow, oh) = (iw, ih);
                let factor = ((dw / iw as f32).max(dh / ih as f32) * 8.)
                    .ceil()
                    .clamp(1., 8.) as usize;
                iw = (ow * factor).div_ceil(8);
                ih = (oh * factor).div_ceil(8);
                if iw * ih * channels > 128 << 20 {
                    return None;
                }
                let key = id.map(|i| (i, iw, ih));
                let hit = key.and_then(|k| cache.borrow_mut().get(&k));
                cached = if let Some(v) = hit {
                    v
                } else {
                    use crate::platform::decode_jpeg;
                    let mut data = Vec::new();
                    input.take((128 << 20) + 1).read_to_end(&mut data).ok()?;
                    if data.len() > 128 << 20 {
                        return None;
                    }
                    if channels == 3
                        && !stencil
                        && !smooth
                        && !d.has(b"SMask")
                        && !d.has(b"DecodeParms")
                        && coverage.is_none()
                        && opacity == 1.0
                        && iw * ih * channels > cache.borrow().limit()
                        && ow * oh > 262144
                        && blocks::paint(
                            &data,
                            [ow, oh],
                            [iw, ih],
                            self.out,
                            self.w,
                            [x, y, dw, dh],
                        )
                    {
                        return Some(());
                    }
                    let pixels =
                        decode_jpeg(&data, ow as u32, oh as u32, channels as u32, factor as u32)?;
                    let v = Rc::new(pixels);
                    if let Some(k) = key {
                        cache.borrow_mut().insert(k, v.clone(), v.capacity());
                    }
                    v
                };
                Box::new(std::io::Cursor::new(cached.as_slice()))
            }
            b"" => input,
            _ => return None,
        };
        let mut mask = if let Some(o) = get(doc, d, b"SMask") {
            let st = o.as_stream().ok()?;
            let mw = num(get(doc, &st.dict, b"Width")?)? as usize;
            let mh = num(get(doc, &st.dict, b"Height")?)? as usize;
            if mw == 0
                || mh == 0
                || mw > 50000
                || mh > 50000
                || num(get(doc, &st.dict, b"BitsPerComponent")?)? != 8.
            {
                return None;
            }
            Some((mw, mh, MaskRows::new(st, mw, mh)?))
        } else {
            None
        };
        let mut row = vec![0; iw * channels];
        let mut read = 0;
        let cols: Vec<_> = (0..self.w)
            .filter_map(|i| {
                let k = ((i as f32 + 0.5 - x) / (a * self.s) * iw as f32).floor();
                (k >= 0. && k < iw as f32).then_some((i, (k as usize) * channels))
            })
            .collect();
        for j in 0..self.h {
            let k = ((j as f32 + 0.5 - y) / (e * self.s) * ih as f32).floor();
            if k < 0. || k >= ih as f32 {
                continue;
            }
            let row = if let Some(f) = resume.as_deref_mut() {
                while f.next <= k as usize {
                    f.decoder.read_exact(&mut f.row).ok()?;
                    f.next += 1;
                }
                &f.row
            } else {
                while read <= k as usize {
                    src.read_exact(&mut row).ok()?;
                    read += 1
                }
                &row
            };
            let line = &mut self.out[j * self.w..(j + 1) * self.w];
            let alpha = match &mut mask {
                Some((mw, mh, rows)) => Some(rows.line(k as usize * *mh / ih, *mw)?),
                None => None,
            };
            if channels == 3
                && !stencil
                && alpha.is_none()
                && coverage.is_none()
                && opacity == 1.
                && !smooth
            {
                for &(i, z) in &cols {
                    line[i] = u32::from_be_bytes([255, row[z], row[z + 1], row[z + 2]]);
                }
                continue;
            }
            for &(i, z) in &cols {
                let rgb = if channels == 1 {
                    row[z] as u32 * 0x10101
                } else {
                    u32::from_be_bytes([0, row[z], row[z + 1], row[z + 2]])
                };
                let rgb = if stencil {
                    if row[z] > 127 {
                        continue;
                    }
                    ink
                } else if smooth && z + channels < iw * channels {
                    let weight = (((i as f32 + 0.5 - x) / dw * iw as f32).fract() * 256.) as u32;
                    let mut val = 0;
                    for ch in 0..3 {
                        let off = z + if channels == 1 { 0 } else { ch };
                        val = (val << 8)
                            | ((row[off] as u32 * (256 - weight)
                                + row[off + channels] as u32 * weight)
                                >> 8)
                    }
                    val
                } else {
                    rgb
                };
                if alpha.is_some() || coverage.is_some() || opacity != 1. {
                    let a = alpha.map_or(255, |data| data[(z / channels) * data.len() / iw] as u32);
                    let a = (a as f64 * opacity.clamp(0., 1.)) as u32
                        * coverage.map_or(255, |v| v[j * self.w + i] as u32)
                        / 255;
                    let mut blend = 0;
                    for shift in [0, 8, 16] {
                        blend |= ((((rgb >> shift) & 255) * a
                            + ((line[i] >> shift) & 255) * (255 - a)
                            + 127)
                            / 255)
                            << shift;
                    }
                    line[i] = blend | 0xff000000;
                } else {
                    line[i] = rgb | 0xff000000;
                }
            }
        }
        Some(())
    }
}
#[derive(Clone, Default)]
struct State<'a> {
    font: &'a [u8],
    size: f32,
    tr: i32,
    b: f32,
    c: f32,
    ly: f32,
    sx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
    lx: f32,
    leading: f32,
    color: u32,
    stroke: u32,
    alpha: [f64; 2],
    m: [f32; 6],
    space: f32,
    word: f32,
    rise: f32,
    hscale: f32,
}
impl Pdf {
    pub fn from_doc(doc: Doc, protected: bool) -> Option<Self> {
        Self::from_shared(std::sync::Arc::new(doc), protected)
    }
    pub fn from_shared(doc: std::sync::Arc<Doc>, protected: bool) -> Option<Self> {
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        Some(Self {
            id: *pages.first()?,
            rotation: 0,
            protected,
            doc,
            images: None,
            pages,
            top: 0.,
            jpeg: Rc::new(crate::cache::images()),
            faces: Rc::new(RefCell::new(Cache::new(2 << 20))),
            flate: Default::default(),
            left: 0.,
            resources: Dict::new(),
            fonts: Default::default(),
            ops: Vec::new(),
        })
    }
    pub fn share(&mut self, p: &Self) {
        self.jpeg = p.jpeg.clone();
        self.faces = p.faces.clone();
        self.flate = p.flate.clone();
    }
    pub fn trim_caches(&mut self) {
        self.jpeg.borrow_mut().clear();
        self.faces.borrow_mut().clear();
        self.flate.borrow_mut().take();
        // Keep the page commands and original font streams. FreeType faces,
        // expanded font bytes and glyphs can be rebuilt together on demand.
        self.fonts.take();
    }
    pub fn cacheable(&self) -> bool {
        !crate::cache::low_memory()
            && self.ops.len() < 50000
            && self.doc.objects.len() < 2048
            && self
                .doc
                .objects
                .values()
                .filter_map(|o| o.as_stream().ok())
                .map(|s| s.content.len())
                .sum::<usize>()
                < 4 << 20
    }
    pub fn load(&mut self, n: i32, size: &mut [f32; 2]) -> bool {
        self.prepare(n, size).is_some()
    }
    fn prepare(&mut self, n: i32, size: &mut [f32; 2]) -> Option<()> {
        self.id = *self.pages.get(n as usize)?;
        let doc = &self.doc;
        let id = self.id;
        let b = inherited(doc, id, b"CropBox")
            .or_else(|| inherited(doc, id, b"MediaBox"))?
            .as_array()
            .ok()?;
        self.left = num(b.first()?)?;
        self.top = num(b.get(3)?)?;
        *size = [num(b.get(2)?)? - self.left, self.top - num(b.get(1)?)?];
        // Release the previous page before inflating the next content stream.
        self.ops.clear();
        if self.ops.capacity() > 8192 {
            self.ops.shrink_to(1024);
        }
        self.resources = Dict::new();
        self.fonts.take();
        let raw = Content::decode(&doc.get_page_content(id).ok()?).ok()?;
        let empty = Dict::new();
        let root = inherited(doc, id, b"Resources")
            .and_then(|o| o.as_dict().ok())
            .unwrap_or(&empty);
        crate::expand::expand(
            doc,
            root,
            raw.operations,
            &mut self.resources,
            &mut self.ops,
            &mut 0,
            0,
        )?;
        self.rotation =
            (inherited(doc, id, b"Rotate").and_then(num).unwrap_or(0.) as i32).rem_euclid(360);
        if self.rotation % 90 != 0 {
            return None;
        }
        for op in &self.ops {
            let arg = &op.operands;
            match op.operator() {
                "BT" | "BMC" | "BDC" | "EMC" | "MP" | "DP" | "i" | "M" | "ri" => {}
                "gs" => {
                    self.opacity(arg.first()?.as_name().ok()?)?;
                }
                "W" | "W*" => {}
                "Tm" | "sh" | "cs" | "sc" | "scn" | "Tr" => {}
                "Do" => {
                    let res = &self.resources;
                    let objs = get(doc, res, b"XObject")?.as_dict().ok()?;
                    let d = &get(doc, objs, arg.first()?.as_name().ok()?)?
                        .as_stream()
                        .ok()?
                        .dict;
                    if d.has(b"Mask") || get(doc, d, b"Subtype")?.as_name().ok()? != b"Image" {
                        return None;
                    }
                    if let Some(space) = get(doc, d, b"ColorSpace") {
                        if !matches!(
                            space.as_name().ok(),
                            Some(b"DeviceRGB" | b"DeviceGray" | b"DeviceCMYK")
                        ) && space
                            .as_array()
                            .ok()
                            .and_then(|a| a.first())
                            .and_then(|o| o.as_name().ok())
                            != Some(b"Indexed")
                        {
                            return None;
                        }
                    }
                    if let Some(f) = get(doc, d, b"Filter") {
                        if !matches!(
                            f.as_name().ok()?,
                            b"FlateDecode" | b"DCTDecode" | b"CCITTFaxDecode" | b"JPXDecode"
                        ) {
                            return None;
                        }
                    }
                }
                "q" | "Q" | "cm" | "Tf" | "Td" | "TD" | "T*" | "Tc" | "Tw" | "TL" | "k" | "K"
                | "Ts" | "Tz" | "\"" | "TJ" | "Tj" | "'" | "ET" | "g" | "G" | "rg" | "RG" | "m"
                | "l" | "c" | "v" | "y" | "re" | "h" | "w" | "j" | "J" | "d" | "S" | "s" | "f"
                | "F" | "f*" | "b" | "b*" | "B" | "B*" | "n" => {}
                _ => return None,
            }
        }

        self.page_fonts()?;
        Some(())
    }
    fn page_fonts(&self) -> Option<&Map<Vec<u8>, Rc<Font>>> {
        if let Some(fonts) = self.fonts.get() {
            return Some(fonts);
        }
        let doc = &self.doc;
        let mut loaded = Map::new();
        if let Some(fonts) = get(doc, &self.resources, b"Font").and_then(|o| o.as_dict().ok()) {
            for (name, f) in fonts.iter() {
                let d = doc.dereference(f).ok()?.1.as_dict().ok()?;
                if !matches!(
                    get(doc, d, b"Subtype")?.as_name().ok()?,
                    b"Type1" | b"TrueType" | b"Type0"
                ) {
                    return None;
                }
                let key = f.as_reference().ok();
                let cached = key.and_then(|k| self.faces.borrow_mut().get(&k));
                let font = if let Some(v) = cached {
                    v
                } else {
                    let v = Rc::new(Font::read(doc, d)?);
                    if let Some(k) = key {
                        self.faces.borrow_mut().insert(
                            k,
                            v.clone(),
                            v._bytes.capacity()
                                + v.gids.capacity()
                                + v.widths.capacity() * 16
                                + 65536,
                        );
                    }
                    v
                };
                loaded.insert(name.clone(), font);
            }
        }
        Some(self.fonts.get_or_init(|| loaded))
    }
    fn opacity(&self, key: &[u8]) -> Option<[Option<f64>; 2]> {
        let doc = &self.doc;
        let res = &self.resources;
        let group = get(doc, res, b"ExtGState")?.as_dict().ok()?;
        let d = get(doc, group, key)?.as_dict().ok()?;
        Some([b"ca", b"CA"].map(|k| get(doc, d, k).and_then(num).map(f64::from)))
    }
    pub fn layout(&self) -> Option<crate::text::Layout> {
        let mut layout = crate::text::Layout::default();
        self.walk(&mut [0], 1, 0, 0, 1., Some(&mut layout))?;
        layout.columns();
        Some(layout)
    }
    pub fn paint(&self, out: &mut [u32], w: i32, x: i32, y: i32, s: f32) -> Option<()> {
        self.walk(out, w, x, y, s, None)
    }
    fn walk(
        &self,
        out: &mut [u32],
        w: i32,
        x: i32,
        y: i32,
        s: f32,
        mut layout: Option<&mut crate::text::Layout>,
    ) -> Option<()> {
        let mut text_clip: Option<Vec<u8>> = None;
        let mut enc = Map::new();
        let mut maps = Map::new();
        if layout.is_some() {
            if let Some(fonts) =
                get(&self.doc, &self.resources, b"Font").and_then(|o| o.as_dict().ok())
            {
                for (name, obj) in fonts.iter() {
                    let d = self.doc.dereference(obj).ok()?.1.as_dict().ok()?;
                    if d.has(b"ToUnicode") {
                        let mut cmap = d.clone();
                        cmap.remove(b"Encoding");
                        maps.insert(name.as_slice(), cmap);
                    }
                }
            }
        }

        if layout.is_some() {
            if let Some(fonts) =
                get(&self.doc, &self.resources, b"Font").and_then(|o| o.as_dict().ok())
            {
                for (name, obj) in fonts.iter() {
                    let dict = self.doc.dereference(obj).ok()?.1.as_dict().ok()?;
                    if let Ok(e) = maps
                        .get(name.as_slice())
                        .unwrap_or(dict)
                        .get_font_encoding(&self.doc)
                    {
                        enc.insert(name.as_slice(), e);
                    }
                }
            }
        }
        let mut cv = Canvas {
            w: w as usize,
            h: out.len() / w as usize,
            out,
            x: x as f32 + self.left * s,
            y: self.top * s - y as f32,
            s,
        };
        let mut g = State {
            alpha: [1., 1.],
            hscale: 1.,
            m: [1., 0., 0., 1., 0., 0.],
            ..Default::default()
        };
        let mut stack = vec![];
        // The caller fills with opaque white. X11 depth 24 ignores the alpha byte.
        let mut values = Vec::with_capacity(6);
        let mut paths = crate::vector::Paths::new(w, cv.h as i32, cv.x, cv.y, s);
        for op in &self.ops {
            let args = op.operands.as_ref();
            let v = |i: usize| num(args.get(i)?);
            let code = op.operator();
            if layout.is_none()
                && matches!(
                    code,
                    "q" | "Q"
                        | "cm"
                        | "m"
                        | "l"
                        | "c"
                        | "v"
                        | "y"
                        | "M"
                        | "re"
                        | "h"
                        | "w"
                        | "J"
                        | "j"
                        | "d"
                        | "W"
                        | "W*"
                        | "n"
                        | "f"
                        | "F"
                        | "f*"
                        | "S"
                        | "s"
                        | "b"
                        | "b*"
                        | "B"
                        | "B*"
                )
            {
                values.clear();
                for a in args {
                    if let Ok(ar) = a.as_array() {
                        for n in ar {
                            values.push(num(n)? as f64)
                        }
                    } else {
                        values.push(num(a)? as f64)
                    }
                }
                paths.cmd(cv.out, code, &values, g.color, g.stroke, g.alpha)?;
            }
            match code {
                "q" => stack.push(g.clone()),
                "Q" => g = stack.pop()?,
                "cm" => {
                    let [a, b, c, d, e, f] = g.m;
                    g.m = [
                        a * v(0)? + c * v(1)?,
                        b * v(0)? + d * v(1)?,
                        a * v(2)? + c * v(3)?,
                        b * v(2)? + d * v(3)?,
                        a * v(4)? + c * v(5)? + e,
                        b * v(4)? + d * v(5)? + f,
                    ];
                }
                "sh" if layout.is_none() => {
                    let shades = get(&self.doc, &self.resources, b"Shading")?
                        .as_dict()
                        .ok()?;
                    let d = get(&self.doc, shades, args.first()?.as_name().ok()?)?
                        .as_dict()
                        .ok()?;
                    gradient::draw(&mut cv, &self.doc, d, g.m, paths.coverage(), g.alpha[0])?
                }
                "sc" | "scn" => {
                    g.color = match args.len() {
                        1 => (v(0)?.clamp(0., 1.) * 255.) as u32 * 0x10101,
                        3 => u32::from_be_bytes([
                            0,
                            (v(0)? * 255.) as u8,
                            (v(1)? * 255.) as u8,
                            (v(2)? * 255.) as u8,
                        ]),
                        _ => return None,
                    }
                }
                "Tr" => g.tr = v(0)? as i32,
                "ET" => {
                    if let Some(mask) = text_clip.take() {
                        paths.clip_text(mask)?
                    }
                }
                "Do" if layout.is_some() => continue,
                "Do" => {
                    let res = &self.resources;
                    let objs = get(&self.doc, res, b"XObject")?.as_dict().ok()?;
                    let (id, obj) = self
                        .doc
                        .dereference(objs.get(args.first()?.as_name().ok()?).ok()?)
                        .ok()?;
                    cv.image(
                        &self.doc,
                        obj.as_stream().ok()?,
                        g.m,
                        self.images.as_ref(),
                        id,
                        &self.jpeg,
                        &self.flate,
                        paths.coverage(),
                        g.alpha[0],
                        g.color,
                    )?;
                }
                "BT" => {
                    g.b = 0.;
                    g.c = 0.;
                    g.ly = 0.;
                    g.sx = 1.;
                    g.sy = 1.;
                    g.tx = 0.;
                    g.ty = 0.;
                    g.lx = 0.;
                }
                "Tf" => {
                    g.font = args.first()?.as_name().ok()?;
                    g.size = v(1)?;
                }
                "Td" | "TD" => {
                    g.lx += g.sx * v(0)? + g.c * v(1)?;
                    g.tx = g.lx;
                    g.ly += g.sy * v(1)? + g.b * v(0)?;
                    g.ty = g.ly;
                    if code == "TD" {
                        g.leading = -v(1)?;
                    }
                }
                "Tm" => {
                    g.b = v(1)?;
                    g.c = v(2)?;
                    g.ly = v(5)?;
                    g.sx = v(0)?;
                    g.sy = v(3)?;
                    g.lx = v(4)?;
                    g.tx = g.lx;
                    g.ty = v(5)?;
                }
                "k" | "K" => {
                    let k = v(3)?;
                    let rgb = u32::from_be_bytes([0, 1, 2, 3].map(|i| {
                        if i == 0 {
                            0
                        } else {
                            ((1. - v(i - 1).unwrap_or(0.) - k).clamp(0., 1.) * 255.) as u8
                        }
                    }));
                    if code == "k" {
                        g.color = rgb
                    } else {
                        g.stroke = rgb
                    }
                }
                "Tz" => g.hscale = v(0)? / 100.,
                "Ts" => g.rise = v(0)?,
                "TL" => g.leading = v(0)?,
                "Tc" => g.space = v(0)?,
                "Tw" => g.word = v(0)?,
                "T*" => {
                    g.tx = g.lx;
                    g.ly -= g.sy * g.leading;
                    g.lx -= g.c * g.leading;
                    g.tx = g.lx;
                    g.ty = g.ly;
                }
                "TJ" | "Tj" | "'" | "\"" => {
                    if code == "\"" {
                        g.word = v(0)?;
                        g.space = v(1)?;
                    }
                    if code == "'" || code == "\"" {
                        g.tx = g.lx;
                        g.ly -= g.sy * g.leading;
                        g.lx -= g.c * g.leading;
                        g.tx = g.lx;
                        g.ty = g.ly;
                    }
                    let font = self.page_fonts()?.get(g.font)?;
                    let items = if code == "TJ" {
                        args.first()?.as_array().ok()?
                    } else {
                        if code == "\"" {
                            args.get(2..)?
                        } else {
                            args
                        }
                    };
                    for item in items {
                        if let Ok(text) = item.as_str() {
                            for unit in text.chunks(if font.cid { 2 } else { 1 }) {
                                let code = if font.cid {
                                    u16::from_be_bytes(unit.try_into().ok()?)
                                } else {
                                    unit[0] as u16
                                };
                                let [a, b, c, d, e, f] = g.m;
                                let (ax, ay, cx, cy) = (
                                    g.sx * a + g.b * c,
                                    g.sx * b + g.b * d,
                                    g.c * a + g.sy * c,
                                    g.c * b + g.sy * d,
                                );
                                let scale = cx.hypot(cy);
                                if scale < 0.00001 {
                                    continue;
                                }
                                let (ox, oy) = (
                                    g.tx * a + g.ty * c + e + g.rise * cx,
                                    g.tx * b + g.ty * d + f + g.rise * cy,
                                );
                                let clip = if layout.is_none() && g.tr >= 4 {
                                    Some(
                                        text_clip
                                            .get_or_insert_with(|| vec![0; cv.w * cv.h])
                                            .as_mut_slice(),
                                    )
                                } else {
                                    None
                                };
                                let advance = g.hscale
                                    * (cv.text(
                                        font,
                                        code,
                                        g.size * scale,
                                        ox,
                                        oy,
                                        g.color,
                                        layout.is_some() || g.tr == 3,
                                        [
                                            ax * g.hscale / scale,
                                            ay * g.hscale / scale,
                                            cx / scale,
                                            cy / scale,
                                        ],
                                        paths.coverage(),
                                        if g.tr == 7 { 0. } else { g.alpha[0] },
                                        clip,
                                    )? / scale
                                        + g.space
                                        + if code == 32 { g.word } else { 0. });
                                g.tx += advance * g.sx;
                                g.ty += advance * g.b;
                                if let Some(l) = layout.as_deref_mut() {
                                    let text = enc
                                        .get(g.font)
                                        .and_then(|e| e.bytes_to_string(unit).ok())
                                        .unwrap_or_else(|| {
                                            encoding_rs::WINDOWS_1252.decode(unit).0.into_owned()
                                        });
                                    let x = ox - self.left;
                                    let y = self.top - oy;
                                    let mut rect = [x, y, x, y];
                                    for u in [0., advance] {
                                        for v in [-0.2 * g.size, 0.82 * g.size] {
                                            let (px, py) =
                                                (x + ax * u + cx * v, y - ay * u - cy * v);
                                            rect = [
                                                rect[0].min(px),
                                                rect[1].min(py),
                                                rect[2].max(px),
                                                rect[3].max(py),
                                            ]
                                        }
                                    }
                                    l.push(&text, rect);
                                }
                            }
                        } else {
                            let adjust = g.hscale * num(item)? * g.size / 1000.;
                            g.tx -= g.sx * adjust;
                            g.ty -= g.b * adjust;
                        }
                    }
                }
                "g" => g.color = (v(0)?.clamp(0., 1.) * 255.) as u32 * 0x10101,
                "rg" => {
                    g.color = u32::from_be_bytes([
                        0,
                        (v(0)? * 255.) as u8,
                        (v(1)? * 255.) as u8,
                        (v(2)? * 255.) as u8,
                    ])
                }
                "G" => g.stroke = (v(0)?.clamp(0., 1.) * 255.) as u32 * 0x10101,
                "RG" => {
                    g.stroke = u32::from_be_bytes([
                        0,
                        (v(0)? * 255.) as u8,
                        (v(1)? * 255.) as u8,
                        (v(2)? * 255.) as u8,
                    ])
                }
                "gs" if layout.is_some() => continue,
                "gs" => {
                    self.set_mask(args.first()?.as_name().ok()?, &cv, &mut paths, g.m)?;
                    for (i, a) in self
                        .opacity(args.first()?.as_name().ok()?)?
                        .into_iter()
                        .enumerate()
                    {
                        if let Some(a) = a {
                            g.alpha[i] = a
                        }
                    }
                }
                _ => {}
            }
        }
        if layout.is_none() {
            crate::reader::draw_fields(self, cv.out, &mut paths);
        }
        drop(paths);
        Some(())
    }
}

impl Pdf {
    fn set_mask(
        &self,
        key: &[u8],
        cv: &Canvas,
        paths: &mut crate::vector::Paths,
        m: [f32; 6],
    ) -> Option<()> {
        let doc = &self.doc;
        let res = &self.resources;
        let states = get(doc, res, b"ExtGState")?.as_dict().ok()?;
        let d = get(doc, states, key)?.as_dict().ok()?;
        if let Some(mode) = get(doc, d, b"BM").and_then(|v| v.as_name().ok()) {
            paths.blend(mode);
        }
        let Some(mask) = get(doc, d, b"SMask") else {
            return Some(());
        };
        if mask.as_name().ok() == Some(b"None") {
            paths.reset_mask();
            return Some(());
        }
        let mask = mask.as_dict().ok()?;
        let lum = get(doc, mask, b"S")?.as_name().ok()? == b"Luminosity";
        let group = get(doc, mask, b"G")?.as_stream().ok()?;
        let content = Content::decode(&group.get_plain_content().ok()?).ok()?;
        let mut values = vec![0; cv.w * cv.h];
        let mut layer = crate::vector::Paths::new(cv.w as i32, cv.h as i32, cv.x, cv.y, cv.s);
        layer.cmd(&mut values, "cm", &m.map(f64::from), 0, 0, [1., 1.])?;
        if let Some(mat) = get(doc, &group.dict, b"Matrix") {
            let a = mat
                .as_array()
                .ok()?
                .iter()
                .map(|o| num(o).map(f64::from))
                .collect::<Option<Vec<_>>>()?;
            layer.cmd(&mut values, "cm", &a, 0, 0, [1., 1.])?;
        }
        let mut fill = 0;
        let mut stroke = 0;
        let mut stack = vec![];
        for op in content.operations {
            let a = op
                .operands
                .iter()
                .map(|o| num(o).map(f64::from))
                .collect::<Option<Vec<_>>>()?;
            let code = op.operator.as_str();
            match code {
                "g" | "G" | "rg" | "RG" => {
                    let c = if a.len() == 1 {
                        (a[0].clamp(0., 1.) * 255.) as u32 * 0x10101
                    } else {
                        u32::from_be_bytes([
                            0,
                            (a.first()? * 255.) as u8,
                            (a.get(1)? * 255.) as u8,
                            (a.get(2)? * 255.) as u8,
                        ])
                    };
                    if code == "g" || code == "rg" {
                        fill = c
                    } else {
                        stroke = c
                    }
                }
                "q" => stack.push((fill, stroke)),
                "Q" => {
                    (fill, stroke) = stack.pop()?;
                }
                _ => {}
            }
            layer.cmd(&mut values, code, &a, fill, stroke, [1., 1.])?;
        }
        drop(layer);
        paths.set_mask(&values, cv.w as i32, cv.h as i32, lum)
    }
}
