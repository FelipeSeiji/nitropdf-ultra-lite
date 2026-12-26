// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{
    dialog,
    reader::Reader,
    text::{Layout, Rect},
};
use std::{
    collections::BTreeMap,
    rc::Rc,
    sync::mpsc::{self, Receiver, TryRecvError},
};
struct Page {
    n: i32,
    layout: Option<Layout>,
    count: usize,
}
pub struct Search {
    cache: crate::cache::Cache<i32, Layout>,
    rx: Option<Receiver<Page>>,
    pub term: String,
    pub ignore: bool,
    counts: BTreeMap<i32, usize>,
    done: i32,
    skipped: i32,
    pub active: Option<(i32, usize)>,
    jump: bool,
    ocr: Option<(i32, Layout)>,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            cache: crate::cache::Cache::new(2 << 20),
            rx: None,
            term: String::new(),
            ignore: false,
            counts: BTreeMap::new(),
            done: 0,
            skipped: 0,
            active: None,
            jump: false,
            ocr: None,
        }
    }
}
impl Search {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn reset(&mut self) {
        self.rx = None;
        self.term.clear();
        self.active = None;
        self.counts.clear();
        self.jump = false;
        self.done = 0;
        self.skipped = 0;
    }
    pub fn install(&mut self, n: i32, l: Layout) {
        self.reset();
        self.ocr = Some((n, l));
    }
    pub fn layout(&mut self, pdf: &mut Reader, i: i32) -> Option<Rc<Layout>> {
        if let Some((_, v)) = self.ocr.as_ref().filter(|p| p.0 == i) {
            return Some(Rc::new(v.clone()));
        }
        if let Some(v) = self.cache.get(&i) {
            return Some(v);
        }
        let l = if i == pdf.current {
            pdf.layout()?
        } else {
            let old = pdf.current;
            let v = pdf.load(i, &mut [0.; 2]).then(|| pdf.layout()).flatten();
            if !pdf.load(old, &mut [0.; 2]) {
                return None;
            }
            v?
        };
        let l = Rc::new(l);
        self.cache.insert(i, l.clone(), l.bytes());
        Some(l)
    }
    pub fn start(&mut self, pdf: &Reader, n: i32) {
        let Some(term) =
            dialog(&["--inputbox", "Pesquisar texto", &self.term]).filter(|s| !s.trim().is_empty())
        else {
            return;
        };
        self.reset();
        self.term = term.clone();
        self.jump = true;
        let source = pdf.source.clone();
        let doc = source.is_none().then(|| pdf.doc.clone());
        let file = pdf.original.clone();
        let external = pdf.force_external;
        let fallback = !pdf.protected && std::env::var("NITRO_FALLBACK").as_deref() == Ok("1");
        let count = pdf.count;
        let ignore = self.ignore;
        let ocr = self.ocr.clone();
        let (tx, rx) = mpsc::sync_channel(2);
        self.rx = Some(rx);
        std::thread::spawn(move || {
            struct Cleanup;
            impl Drop for Cleanup {
                fn drop(&mut self) {
                    extern "C" {
                        fn finish_fonts();
                    }
                    unsafe { finish_fonts() }
                }
            }
            let _cleanup = Cleanup;
            let mut full = doc.and_then(|d| crate::engine::Pdf::from_doc(d, false));
            for k in 0..count {
                let i = ((n as i64 + k as i64) % count as i64) as i32;
                let layout = (|| {
                    if let Some((_, l)) = ocr.as_ref().filter(|v| v.0 == i) {
                        return Some(l.clone());
                    }
                    if external {
                        return crate::external::layout(file.as_ref()?, i);
                    }
                    let mut page;
                    let (p, local) = if let Some(s) = &source {
                        page = s.page(i)?;
                        (&mut page, 0)
                    } else {
                        (full.as_mut()?, i)
                    };
                    if p.load(local, &mut [0.; 2]) {
                        p.layout()
                    } else if fallback {
                        crate::external::layout(file.as_ref()?, i)
                    } else {
                        None
                    }
                })();
                let hits = layout
                    .as_ref()
                    .map_or(0, |l| l.occurrences(&term, ignore).len());
                if tx
                    .send(Page {
                        n: i,
                        layout,
                        count: hits,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
    }
    pub fn poll(&mut self) -> Option<i32> {
        let mut dest = None;
        for _ in 0..16 {
            let Some(rx) = &self.rx else { break };
            match rx.try_recv() {
                Ok(Page { n, layout, count }) => {
                    self.done += 1;
                    if let Some(l) = layout {
                        if l.truncated {
                            self.skipped += 1
                        }
                        let bytes = l.bytes();
                        self.cache.insert(n, Rc::new(l), bytes);
                    } else {
                        self.skipped += 1
                    }
                    if count > 0 {
                        self.counts.insert(n, count);
                        if self.jump {
                            self.jump = false;
                            self.active = Some((n, 0));
                            dest = Some(n);
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    if self.counts.is_empty() {
                        dialog(&[
                            "--msgbox",
                            &format!(
                                "Texto não encontrado. Páginas incompletas ou indisponíveis — {}",
                                self.skipped
                            ),
                        ]);
                    }
                    break;
                }
            }
        }
        dest
    }
    pub fn manual(&mut self) {
        self.jump = false
    }
    pub fn step(&mut self, n: i32, back: bool) -> Option<i32> {
        self.jump = false;
        let mut candidates = self
            .counts
            .iter()
            .flat_map(|(&p, &num)| (0..num).map(move |i| (p, i)));
        let target = if back {
            let key = self.active.filter(|v| v.0 == n).unwrap_or((n, usize::MAX));
            candidates
                .clone()
                .rev()
                .find(|p| *p < key)
                .or_else(|| candidates.next_back())
        } else {
            candidates
                .clone()
                .find(|p| {
                    p.0 > n || (p.0 == n && self.active.is_none_or(|v| v.0 != n || p.1 > v.1))
                })
                .or_else(|| candidates.next())
        }?;
        self.active = Some(target);
        Some(target.0)
    }
    pub fn status(&self, total: i32) -> String {
        if self.term.is_empty() {
            return String::new();
        }
        let index = self.active.map_or(0, |(p, i)| {
            self.counts.range(..p).map(|(_, n)| *n).sum::<usize>() + i + 1
        });
        let mut label = format!("  |  {} de {}", index, self.counts.values().sum::<usize>());
        if self.busy() {
            label += &format!("  •  busca {}/{total}", self.done)
        }
        if self.skipped > 0 {
            label += &format!("  •  {} incompletas", self.skipped)
        }
        label
    }
    pub fn marks(&mut self, pdf: &mut Reader, n: i32) -> (Vec<Rect>, Vec<Rect>) {
        if !self.counts.contains_key(&n) {
            return Default::default();
        }
        let Some(l) = self.layout(pdf, n) else {
            return Default::default();
        };
        let mut hits = l.occurrences(&self.term, self.ignore);
        let active = if let Some((_, i)) = self.active.filter(|p| p.0 == n && p.1 < hits.len()) {
            hits.remove(i)
        } else {
            vec![]
        };
        (active, hits.into_iter().flatten().collect())
    }
}
#[test]
fn wrap_both_directions() {
    let mut s = Search::default();
    s.counts.insert(1, 2);
    s.counts.insert(4, 1);
    assert_eq!(s.step(0, false), Some(1));
    assert_eq!(s.step(1, false), Some(1));
    assert_eq!(s.active, Some((1, 1)));
    assert_eq!(s.step(1, false), Some(4));
    assert_eq!(s.step(4, false), Some(1));
    assert_eq!(s.step(1, true), Some(4))
}
