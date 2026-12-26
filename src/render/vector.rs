// SPDX-License-Identifier: AGPL-3.0-or-later
use std::rc::Rc;
use tiny_skia::*;
#[derive(Clone, Default)]
struct State {
    mat: Transform,
    stroke: Stroke,
    mode: BlendMode,
    clip: Option<Rc<Mask>>,
    soft: Option<Rc<Mask>>,
    combined: Option<Rc<Mask>>,
}
impl State {
    fn coverage(&mut self) -> Option<&Mask> {
        match (&self.clip, &self.soft) {
            (Some(c), Some(s)) => Some(&**self.combined.get_or_insert_with(|| {
                let mut m = (**c).clone();
                for (a, b) in m.data_mut().iter_mut().zip(s.data()) {
                    *a = ((*a as u16 * *b as u16 + 127) / 255) as u8
                }
                Rc::new(m)
            })),
            (c, s) => c.as_deref().or(s.as_deref()),
        }
    }
}
pub struct Paths {
    w: u32,
    h: u32,
    state: State,
    stack: Vec<State>,
    path: PathBuilder,
    pending: Option<FillRule>,
    font: Option<Vec<u8>>,
}
fn rule(op: &str) -> FillRule {
    if op.ends_with('*') {
        FillRule::EvenOdd
    } else {
        FillRule::Winding
    }
}
fn swap(p: &mut [u32]) {
    for v in p {
        *v = (*v & 0xff00ff00) | ((*v & 255) << 16) | ((*v >> 16) & 255)
    }
}
impl Paths {
    pub fn new(w: i32, h: i32, x: f32, y: f32, s: f32) -> Self {
        Self {
            w: w as u32,
            h: h as u32,
            state: State {
                mat: Transform::from_row(s, 0., 0., -s, -x, y),
                ..Default::default()
            },
            stack: vec![],
            path: PathBuilder::new(),
            pending: None,
            font: None,
        }
    }
    fn clip(&mut self, path: Option<&Path>, rule: FillRule) -> Option<()> {
        let st = &mut self.state;
        let mut m = Mask::new(self.w, self.h)?;
        if let Some(p) = path {
            m.fill_path(p, rule, true, st.mat);
            if let Some(old) = &st.clip {
                for (a, b) in m.data_mut().iter_mut().zip(old.data()) {
                    *a = ((*a as u16 * *b as u16 + 127) / 255) as u8
                }
            }
        }
        st.clip = Some(Rc::new(m));
        st.combined = None;
        Some(())
    }
    fn paint(
        &mut self,
        out: &mut [u32],
        path: &Path,
        rgb: u32,
        alpha: f64,
        fill: Option<FillRule>,
    ) -> Option<()> {
        let st = &mut self.state;
        if fill.is_some()
            && alpha == 1.
            && st.mode == BlendMode::SourceOver
            && st.clip.is_none()
            && st.soft.is_none()
            && solid_rect(out, self.w, self.h, path, st.mat, rgb)
        {
            return Some(());
        }
        let mut paint = Paint::default();
        paint.blend_mode = st.mode;
        // Native XRGB pixels are BGRA in memory on x86. Only HSL needs actual RGB order.
        let hsl = matches!(
            st.mode,
            BlendMode::Hue | BlendMode::Color | BlendMode::Saturation | BlendMode::Luminosity
        );
        let [_, r, g, b] = rgb.to_be_bytes();
        let a = (alpha.clamp(0., 1.) * 255.).round() as u8;
        if hsl {
            paint.set_color_rgba8(r, g, b, a);
            swap(out)
        } else {
            paint.set_color_rgba8(b, g, r, a)
        }
        let mut pix = PixmapMut::from_bytes(bytemuck::cast_slice_mut(out), self.w, self.h)?;
        let mat = st.mat;
        if let Some(rule) = fill {
            pix.fill_path(path, &paint, rule, mat, st.coverage())
        } else {
            let line = st.stroke.clone();
            pix.stroke_path(path, &paint, &line, mat, st.coverage())
        }
        if hsl {
            swap(out)
        }
        Some(())
    }
    pub fn cmd(
        &mut self,
        out: &mut [u32],
        op: &str,
        v: &[f64],
        fill: u32,
        stroke: u32,
        alpha: [f64; 2],
    ) -> Option<()> {
        let a = |i: usize| v.get(i).map(|n| *n as f32);
        let st = &mut self.state;
        let p = &mut self.path;
        match op {
            "q" => self.stack.push(st.clone()),
            "Q" => *st = self.stack.pop()?,
            "cm" => {
                st.mat = st.mat.pre_concat(Transform::from_row(
                    a(0)?,
                    a(1)?,
                    a(2)?,
                    a(3)?,
                    a(4)?,
                    a(5)?,
                ))
            }
            "m" => p.move_to(a(0)?, a(1)?),
            "l" => p.line_to(a(0)?, a(1)?),
            "c" => p.cubic_to(a(0)?, a(1)?, a(2)?, a(3)?, a(4)?, a(5)?),
            "v" => {
                let t = p.last_point()?;
                p.cubic_to(t.x, t.y, a(0)?, a(1)?, a(2)?, a(3)?)
            }
            "y" => p.cubic_to(a(0)?, a(1)?, a(2)?, a(3)?, a(2)?, a(3)?),
            "re" => {
                let (x, y, w, h) = (a(0)?, a(1)?, a(2)?, a(3)?);
                p.move_to(x, y);
                p.line_to(x + w, y);
                p.line_to(x + w, y + h);
                p.line_to(x, y + h);
                p.close()
            }
            "h" => p.close(),
            "w" => st.stroke.width = a(0)?.max(0.1),
            "M" => st.stroke.miter_limit = a(0)?.max(1.),
            "J" => {
                st.stroke.line_cap = match a(0)? as i32 {
                    1 => LineCap::Round,
                    2 => LineCap::Square,
                    _ => LineCap::Butt,
                }
            }
            "j" => {
                st.stroke.line_join = match a(0)? as i32 {
                    1 => LineJoin::Round,
                    2 => LineJoin::Bevel,
                    _ => LineJoin::Miter,
                }
            }
            "d" => {
                let (offset, arr) = v.split_last()?;
                let mut d: Vec<_> = arr.iter().map(|n| *n as f32).collect();
                if d.len() % 2 == 1 {
                    d.extend_from_within(..)
                }
                st.stroke.dash = StrokeDash::new(d, *offset as f32)
            }
            "W" | "W*" => self.pending = Some(rule(op)),
            "f" | "F" | "f*" | "S" | "s" | "b" | "b*" | "B" | "B*" | "n" => {
                if matches!(op, "s" | "b" | "b*") {
                    p.close()
                }
                let path = std::mem::take(p).finish();
                if let Some(ref path) = path {
                    if !matches!(op, "S" | "s" | "n") {
                        self.paint(out, path, fill, alpha[0], Some(rule(op)))?
                    }
                    if !matches!(op, "f" | "F" | "f*" | "n") {
                        self.paint(out, path, stroke, alpha[1], None)?
                    }
                }
                if let Some(r) = self.pending.take() {
                    self.clip(path.as_ref(), r)?
                }
            }
            _ => {}
        }
        Some(())
    }
    pub fn reset_mask(&mut self) {
        self.state.soft = None;
        self.state.combined = None
    }
    pub fn set_mask(&mut self, values: &[u32], w: i32, h: i32, lum: bool) -> Option<()> {
        let data = values
            .iter()
            .map(|&v| {
                if lum {
                    (((v >> 16 & 255) * 77 + (v >> 8 & 255) * 150 + (v & 255) * 29) >> 8) as u8
                } else {
                    (v >> 24) as u8
                }
            })
            .collect();
        self.state.soft = Some(Rc::new(Mask::from_vec(
            data,
            IntSize::from_wh(w as u32, h as u32)?,
        )?));
        self.state.combined = None;
        Some(())
    }
    pub fn blend(&mut self, mode: &[u8]) {
        self.state.mode = match mode {
            b"Multiply" => BlendMode::Multiply,
            b"Screen" => BlendMode::Screen,
            b"Overlay" => BlendMode::Overlay,
            b"Darken" => BlendMode::Darken,
            b"Lighten" => BlendMode::Lighten,
            b"ColorDodge" => BlendMode::ColorDodge,
            b"ColorBurn" => BlendMode::ColorBurn,
            b"HardLight" => BlendMode::HardLight,
            b"SoftLight" => BlendMode::SoftLight,
            b"Difference" => BlendMode::Difference,
            b"Exclusion" => BlendMode::Exclusion,
            b"Hue" => BlendMode::Hue,
            b"Saturation" => BlendMode::Saturation,
            b"Color" => BlendMode::Color,
            b"Luminosity" => BlendMode::Luminosity,
            _ => BlendMode::SourceOver,
        }
    }
    pub fn field(&mut self, out: &mut [u32], r: [f64; 4], value: &str) {
        if value.is_empty() {
            return;
        }
        let [x, y, x1, y1] = r.map(|n| n as f32);
        let Some(rect) = Rect::from_ltrb(x, y, x1, y1) else {
            return;
        };
        // Reject invisible fields before reading the font or allocating a clip.
        if let Some(b) = rect.transform(self.state.mat) {
            if b.right() < -1.
                || b.bottom() < -1.
                || b.left() > self.w as f32 + 1.
                || b.top() > self.h as f32 + 1.
            {
                return;
            }
        }
        let data = self.font.get_or_insert_with(|| {
            std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").unwrap_or_default()
        });
        let Ok(face) = ttf_parser::Face::parse(data, 0) else {
            return;
        };
        let size = ((y1 - y) * 0.68).clamp(4., 12.);
        let scale = size / face.units_per_em() as f32;
        let mut pen = x + 2.;
        let baseline = y + (y1 - y - size) * 0.5 + size * 0.18;
        let mut all = PathBuilder::new();
        for ch in value.chars().take(4096) {
            if pen >= x1 {
                break;
            }
            let id = face.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
            let mut glyph = Outline(PathBuilder::new());
            face.outline_glyph(id, &mut glyph);
            if let Some(path) = glyph
                .0
                .finish()
                .and_then(|p| p.transform(Transform::from_row(scale, 0., 0., scale, pen, baseline)))
            {
                all.push_path(&path)
            }
            pen += face.glyph_hor_advance(id).unwrap_or_default() as f32 * scale;
        }
        if let Some(path) = all.finish() {
            let saved = self.state.clone();
            if self
                .clip(Some(&PathBuilder::from_rect(rect)), FillRule::Winding)
                .is_some()
            {
                let _ = self.paint(out, &path, 0, 1., Some(FillRule::Winding));
            }
            self.state = saved;
        }
    }
}
struct Outline(PathBuilder);
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y)
    }
    fn quad_to(&mut self, x: f32, y: f32, u: f32, v: f32) {
        self.0.quad_to(x, y, u, v)
    }
    fn curve_to(&mut self, x: f32, y: f32, u: f32, v: f32, a: f32, b: f32) {
        self.0.cubic_to(x, y, u, v, a, b)
    }
    fn close(&mut self) {
        self.0.close()
    }
}

// Opaque single rectangles on the pixel grid need neither an AA mask nor
// a generic scan converter. Fractional edges stay with the full rasterizer.
fn solid_rect(out: &mut [u32], w: u32, h: u32, path: &Path, mat: Transform, rgb: u32) -> bool {
    use tiny_skia::PathSegment::*;
    let mut it = path.segments();
    if path.len() != 5
        || !matches!(
            (it.next(), it.next(), it.next(), it.next(), it.next()),
            (
                Some(MoveTo(_)),
                Some(LineTo(_)),
                Some(LineTo(_)),
                Some(LineTo(_)),
                Some(Close)
            )
        )
        || mat.kx != 0.
        || mat.ky != 0.
    {
        return false;
    }
    let [a, b, c, d] = path.points() else {
        return false;
    };
    if a.y != b.y || b.x != c.x || c.y != d.y || d.x != a.x {
        return false;
    }
    let Some(r) = path.bounds().transform(mat) else {
        return false;
    };
    let [l, t, r, b] = [
        r.left().clamp(0., w as f32),
        r.top().clamp(0., h as f32),
        r.right().clamp(0., w as f32),
        r.bottom().clamp(0., h as f32),
    ];
    if [l, t, r, b].iter().any(|v| v.fract() != 0.) {
        return false;
    }
    for row in out
        .chunks_exact_mut(w as usize)
        .take(b as usize)
        .skip(t as usize)
    {
        row[l as usize..r as usize].fill(0xff000000 | rgb);
    }
    true
}
impl Paths {
    pub fn coverage(&mut self) -> Option<&[u8]> {
        self.state.coverage().map(|m| m.data())
    }
}
impl Paths {
    pub fn clip_text(&mut self, mut alpha: Vec<u8>) -> Option<()> {
        if let Some(old) = &self.state.clip {
            for (a, b) in alpha.iter_mut().zip(old.data()) {
                *a = ((*a as u16 * *b as u16 + 127) / 255) as u8
            }
        }
        self.state.clip = Some(Rc::new(Mask::from_vec(
            alpha,
            IntSize::from_wh(self.w, self.h)?,
        )?));
        self.state.combined = None;
        Some(())
    }
}
