// SPDX-License-Identifier: AGPL-3.0-or-later
pub type Rect = [f32; 4];
pub fn rotate([x, y]: [f32; 2], [w, h]: [f32; 2], r: i32) -> [f32; 2] {
    match r {
        90 => [h - y, x],
        180 => [w - x, h - y],
        270 => [y, w - x],
        _ => [x, y],
    }
}
pub fn bounds(a: [f32; 2], b: [f32; 2]) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}
#[derive(Default)]
pub struct Layout {
    pub text: String,
    lower: String,
    spans: Vec<(usize, usize, Rect)>,
}
impl Layout {
    pub fn push(&mut self, s: &str, r: Rect) {
        if self.spans.len() >= 200000 || s.is_empty() {
            return;
        }
        if let Some((_, _, p)) = self.spans.last() {
            let h = (r[3] - r[1]).abs();
            if (r[3] - p[3]).abs() > h * 0.6 {
                self.text.push('\n');
                self.lower.push('\n')
            } else if r[0] - p[2] > h * 0.19 && !self.text.ends_with(' ') {
                self.text.push(' ');
                self.lower.push(' ')
            }
        }
        self.spans.push((self.text.len(), self.lower.len(), r));
        self.text.push_str(s);
        self.lower.push_str(&s.to_lowercase());
    }
    pub fn all(&self) -> Vec<Rect> {
        self.spans.iter().map(|v| v.2).collect()
    }
    pub fn bytes(&self) -> usize {
        self.text.capacity()
            + self.lower.capacity()
            + self.spans.capacity() * std::mem::size_of::<(usize, usize, Rect)>()
    }
    pub fn find(&self, term: &str, start: usize) -> Option<(usize, Vec<Rect>)> {
        let at = start + self.lower.get(start..)?.find(term)?;
        let end = at + term.len();
        let i = self.spans.partition_point(|v| v.1 <= at).saturating_sub(1);
        Some((
            end,
            self.spans[i..]
                .iter()
                .take_while(|v| v.1 < end)
                .map(|v| v.2)
                .collect(),
        ))
    }
    pub fn select(&self, a: [f32; 2], b: [f32; 2]) -> Option<(String, Vec<Rect>)> {
        let nearest = |p: [f32; 2]| {
            self.spans
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, _, r))| {
                    let dx = (r[0] - p[0]).max(p[0] - r[2]).max(0.);
                    let dy = (r[1] - p[1]).max(p[1] - r[3]).max(0.);
                    (dx * dx + dy * dy * 16.) as u64
                })
                .map(|(i, _)| i)
        };
        let (u, v) = (nearest(a)?, nearest(b)?);
        let (i, j) = (u.min(v), u.max(v));
        let end = self.spans.get(j + 1).map_or(self.text.len(), |v| v.0);
        Some((
            self.text[self.spans[i].0..end].trim_end().to_owned(),
            self.spans[i..=j].iter().map(|v| v.2).collect(),
        ))
    }
}
#[test]
fn repeated() {
    let mut l = Layout::default();
    l.push("Ação", [10., 20., 42., 32.]);
    l.push("AÇÃO", [10., 50., 42., 62.]);
    let (p, r) = l.find("ação", 0).unwrap();
    assert_eq!(r[0][0], 10.);
    assert_eq!(l.find("ação", p).unwrap().1[0][1], 50.);
    assert_eq!(l.select([40., 52.], [12., 21.]).unwrap().0, "Ação\nAÇÃO");
}
