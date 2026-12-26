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
#[derive(Default, Clone)]
pub struct Layout {
    pub truncated: bool,
    pub text: String,
    lower: String,
    spans: Vec<(u32, u32, Rect)>,
}
impl Layout {
    pub fn push(&mut self, s: &str, r: Rect) {
        if self.spans.len() >= 500000 || self.text.len() + s.len() > 32 << 20 {
            self.truncated = true;
            return;
        }
        if s.is_empty() {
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
        self.spans
            .push((self.text.len() as u32, self.lower.len() as u32, r));
        self.text.push_str(s);
        self.lower.push_str(&s.to_lowercase());
    }
    pub fn all(&self) -> Vec<Rect> {
        self.spans.iter().map(|v| v.2).collect()
    }
    pub fn bytes(&self) -> usize {
        self.text.capacity()
            + self.lower.capacity()
            + self.spans.capacity() * std::mem::size_of::<(u32, u32, Rect)>()
    }
    #[cfg(test)]
    pub fn find(&self, term: &str, start: usize) -> Option<(usize, Vec<Rect>)> {
        let at = start + self.lower.get(start..)?.find(term)?;
        let end = at + term.len();
        let i = self
            .spans
            .partition_point(|v| v.1 as usize <= at)
            .saturating_sub(1);
        Some((
            end,
            self.spans[i..]
                .iter()
                .take_while(|v| (v.1 as usize) < end)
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
        let end = self
            .spans
            .get(j + 1)
            .map_or(self.text.len(), |v| v.0 as usize);
        Some((
            self.text[self.spans[i].0 as usize..end]
                .trim_end()
                .to_owned(),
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
impl Layout {
    pub fn word_box(&mut self, word: &str, r: Rect) {
        let dx = (r[2] - r[0]) / word.chars().count().max(1) as f32;
        for (i, c) in word.chars().enumerate() {
            let x = r[0] + i as f32 * dx;
            self.push(c.encode_utf8(&mut [0; 4]), [x, r[1], x + dx, r[3]])
        }
    }
}
pub fn fold(s: &str, ignore: bool) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    let low = s.to_lowercase();
    if !ignore {
        return low;
    }
    low.nfd().filter(|c| !is_combining_mark(*c)).collect()
}
impl Layout {
    fn part(&self, i: usize) -> &str {
        let a = self.spans[i].0 as usize;
        let b = self
            .spans
            .get(i + 1)
            .map_or(self.text.len(), |v| v.0 as usize);
        &self.text[a..b]
    }
    pub fn hits(&self, term: &str, ignore: bool) -> usize {
        let t = fold(term, ignore);
        if t.is_empty() {
            0
        } else if ignore {
            fold(&self.text, true).matches(&t).count()
        } else {
            self.lower.matches(&t).count()
        }
    }
    pub fn occurrences(&self, term: &str, ignore: bool) -> Vec<Vec<Rect>> {
        let term = fold(term, ignore);
        if term.is_empty() {
            return vec![];
        }
        let mut folded = String::new();
        let mut offsets = Vec::new();
        if ignore {
            for i in 0..self.spans.len() {
                offsets.push(folded.len());
                folded.push_str(&fold(self.part(i), true));
            }
        }
        let src = if ignore { &folded } else { &self.lower };
        let at = |i: usize| {
            if ignore {
                offsets[i]
            } else {
                self.spans[i].1 as usize
            }
        };
        src.match_indices(&term)
            .filter_map(|(a, _)| {
                let mut lo = 0;
                let mut hi = self.spans.len();
                while lo < hi {
                    let m = (hi + lo) / 2;
                    if at(m) <= a {
                        lo = m + 1
                    } else {
                        hi = m
                    }
                }
                let spans = (lo.saturating_sub(1)..self.spans.len())
                    .take_while(|&i| at(i) < a + term.len())
                    .map(|i| self.spans[i].2)
                    .collect::<Vec<_>>();
                (!spans.is_empty()).then_some(spans)
            })
            .collect()
    }
    pub fn word(&self, [x, y]: [f32; 2]) -> Option<(String, Vec<Rect>)> {
        let i = self.spans.iter().position(|v| {
            let [a, b, c, d] = v.2;
            x >= a && x <= c && y >= b && y <= d
        })?;
        let valid = |j: usize| self.part(j).starts_with(char::is_alphanumeric);
        if !valid(i) {
            return None;
        }
        let (mut a, mut b) = (i, i);
        while a > 0 && valid(a - 1) && !self.part(a - 1).ends_with(char::is_whitespace) {
            a -= 1
        }
        while b + 1 < self.spans.len()
            && valid(b + 1)
            && !self.part(b).ends_with(char::is_whitespace)
        {
            b += 1
        }
        Some(self.range(a, b))
    }
    fn range(&self, a: usize, b: usize) -> (String, Vec<Rect>) {
        let end = self
            .spans
            .get(b + 1)
            .map_or(self.text.len(), |v| v.0 as usize);
        (
            self.text[self.spans[a].0 as usize..end].trim_end().into(),
            self.spans[a..=b].iter().map(|v| v.2).collect(),
        )
    }
    pub fn edge(&self, p: [f32; 2], after: bool) -> Option<(String, Vec<Rect>)> {
        let r = if after {
            self.spans.last()?
        } else {
            self.spans.first()?
        }
        .2;
        self.select(p, [(r[0] + r[2]) / 2., (r[1] + r[3]) / 2.])
    }
    // Only reorder when two repeated, aligned columns have a clear gutter.
    pub fn columns(&mut self) {
        if self.spans.len() < 6 {
            return;
        }
        let mut runs = vec![0];
        for i in 1..self.spans.len() {
            let a = self.spans[i - 1].2;
            let b = self.spans[i].2;
            let h = (b[3] - b[1]).abs().max(1.);
            if (a[3] - b[3]).abs() > 0.6 * h || b[0] - a[2] > 3. * h || b[0] < a[0] - h {
                runs.push(i)
            }
        }
        if runs.len() < 6 {
            return;
        }
        let left = runs
            .iter()
            .map(|i| self.spans[*i].2[0])
            .fold(f32::MAX, f32::min);
        let right = runs
            .iter()
            .map(|i| self.spans[*i].2[0])
            .fold(f32::MIN, f32::max);
        let h = (self.spans[0].2[3] - self.spans[0].2[1]).abs().max(1.);
        if right - left < 7. * h {
            return;
        }
        let side = |i: usize| self.spans[i].2[0] > (right + left) * 0.5;
        let mut ranges = Vec::new();
        let mut count = [0; 2];
        for (j, &a) in runs.iter().enumerate() {
            let end = runs.get(j + 1).copied().unwrap_or(self.spans.len());
            let s = side(a);
            let r = self.spans[a].2;
            if (r[0] - if s { right } else { left }).abs() > h * 2.
                || (!s && self.spans[end - 1].2[2] > right - h)
            {
                return;
            }
            count[s as usize] += 1;
            ranges.push((s, r[1], a, end));
        }
        if count.iter().any(|v| *v < 3) {
            return;
        }
        ranges.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut new = Self::default();
        for (_, _, a, b) in ranges {
            for i in a..b {
                let t = self.part(i);
                new.push(
                    if t.trim().is_empty() {
                        " "
                    } else {
                        t.trim_end()
                    },
                    self.spans[i].2,
                )
            }
        }
        new.truncated = self.truncated;
        *self = new;
    }
}
