// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::reader::Reader;
use lopdf::{Dictionary, Object as O, ObjectId as Id};
impl Reader {
    fn obj(&self, id: Id) -> Option<O> {
        if let Some(src) = &self.source {
            src.object(id, 0)
        } else {
            self.doc.objects.get(&id).cloned()
        }
    }
    fn resolve(&self, o: &O) -> Option<O> {
        match o {
            O::Reference(id) => self.obj(*id),
            _ => Some(o.clone()),
        }
    }
    fn catalog(&self) -> Option<O> {
        let t = self
            .source
            .as_ref()
            .map_or(&self.doc.trailer, |s| &s.trailer);
        self.resolve(t.get(b"Root").ok()?)
    }
    fn page_number(&self, mut id: Id) -> Option<i32> {
        if self.source.is_none() {
            return self.pages.iter().position(|p| *p == id).map(|n| n as i32);
        }
        let mut n = 0i32;
        for _ in 0..64 {
            let node = self.obj(id)?;
            let d = node.as_dict().ok()?;
            let Ok(parent) = d.get(b"Parent") else {
                return (n < self.count).then_some(n);
            };
            let p = parent.as_reference().ok()?;
            let parent = self.obj(p)?;
            let kids = parent.as_dict().ok()?.get(b"Kids").ok()?.as_array().ok()?;
            let pos = kids
                .iter()
                .position(|o| o.as_reference().ok() == Some(id))?;
            for child in &kids[..pos] {
                let o = self.resolve(child)?;
                let count = o
                    .as_dict()
                    .ok()?
                    .get(b"Count")
                    .and_then(O::as_i64)
                    .unwrap_or(1);
                n = n.checked_add(i32::try_from(count).ok()?)?;
            }
            id = p;
        }
        None
    }
    fn target(&self, d: &Dictionary) -> Option<i32> {
        let dest = if let Ok(v) = d.get(b"Dest") {
            self.resolve(v)?
        } else {
            let a = self.resolve(d.get(b"A").ok()?)?;
            let a = a.as_dict().ok()?;
            if a.get(b"S").ok()?.as_name().ok()? != b"GoTo" {
                return None;
            }
            self.resolve(a.get(b"D").ok()?)?
        };
        let dest = if let Ok(name) = dest.as_name().or_else(|_| dest.as_str()) {
            let cat = self.catalog()?;
            let names = self.resolve(cat.as_dict().ok()?.get(b"Dests").ok()?)?;
            self.resolve(names.as_dict().ok()?.get(name).ok()?)?
        } else {
            dest
        };
        let a = dest
            .as_dict()
            .ok()
            .and_then(|d| d.get(b"D").ok())
            .unwrap_or(&dest)
            .as_array()
            .ok()?;
        self.page_number(a.first()?.as_reference().ok()?)
    }
    pub fn link(&self, [x, y]: [f32; 2]) -> Option<i32> {
        let [x, y] = if self.external {
            crate::text::rotate([x, y], self.dim, (360 - self.pdf.rotation) % 360)
        } else {
            [x, y]
        };
        let (x, y) = (x + self.left, self.top - y);
        let ann = self
            .doc
            .get_dictionary(self.id)
            .ok()?
            .get_deref(b"Annots", &self.doc)
            .ok()?
            .as_array()
            .ok()?;
        ann.iter().find_map(|o| {
            let d = self.doc.dereference(o).ok()?.1.as_dict().ok()?;
            if d.get(b"Subtype").ok()?.as_name().ok()? != b"Link" {
                return None;
            }
            let r = d.get_deref(b"Rect", &self.doc).ok()?.as_array().ok()?;
            let f = |i: usize| r.get(i)?.as_float().ok();
            let [a, b, c, d2] = crate::text::bounds([f(0)?, f(1)?], [f(2)?, f(3)?]);
            if x >= a && x <= c && y >= b && y <= d2 {
                self.target(d)
            } else {
                None
            }
        })
    }
    pub fn outline(&self) -> Option<i32> {
        let mut menu = vec!["--menu".to_string(), "Marcadores do documento".into()];
        let mut stack = vec![];
        let mut seen = std::collections::HashSet::new();
        if let Some(o) = self
            .catalog()
            .and_then(|c| self.resolve(c.as_dict().ok()?.get(b"Outlines").ok()?))
        {
            stack.push((o, 0usize));
        }
        while let Some((o, depth)) = stack.pop() {
            let d = o.as_dict().ok()?;
            if let Some(n) = self.target(d) {
                let title = d
                    .get(b"Title")
                    .ok()
                    .and_then(|s| lopdf::decode_text_string(s).ok())
                    .unwrap_or_default();
                menu.push((n + 1).to_string());
                menu.push(format!(
                    "{}{}",
                    "  ".repeat(depth.min(12)),
                    title.chars().take(120).collect::<String>()
                ));
            }
            if seen.len() >= 1000 {
                break;
            }
            for (k, level) in [(b"Next".as_slice(), depth), (b"First", depth + 1)] {
                if let Ok(id) = d.get(k).and_then(O::as_reference) {
                    if seen.insert(id) {
                        if let Some(v) = self.obj(id) {
                            stack.push((v, level));
                        }
                    }
                }
            }
        }
        if menu.len() == 2 {
            crate::dialog(&["--msgbox", "Nenhum marcador compatível."]);
            return None;
        }
        crate::dialog(&menu.iter().map(String::as_str).collect::<Vec<_>>())?
            .parse::<i32>()
            .ok()?
            .checked_sub(1)
    }
}
