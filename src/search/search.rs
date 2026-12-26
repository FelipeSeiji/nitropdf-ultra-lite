// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{
    dialog,
    reader::Reader,
    text::{Layout, Rect},
};
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
struct Page {
    n: i32,
    layout: Option<Arc<Layout>>,
    count: usize,
}
pub struct Search {
    cache: BTreeMap<i32, Arc<Layout>>,
    order: std::collections::VecDeque<i32>,
    used: usize,
    total: usize,
    cancel: Arc<AtomicBool>,
    pub live: bool,
    rx: Option<Receiver<Page>>,
    pub term: String,
    pub ignore: bool,
    counts: BTreeMap<i32, usize>,
    done: i32,
    skipped: i32,
    pub active: Option<(i32, usize)>,
    jump: bool,
    ocr: BTreeMap<i32, Arc<Layout>>,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            cache: Default::default(),
            order: Default::default(),
            used: 0,
            total: 0,
            cancel: Default::default(),
            live: false,
            rx: None,
            term: String::new(),
            ignore: false,
            counts: BTreeMap::new(),
            done: 0,
            skipped: 0,
            active: None,
            jump: false,
            ocr: Default::default(),
        }
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Search {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn reset(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.total = 0;
        self.rx = None;
        self.term.clear();
        self.active = None;
        self.counts.clear();
        self.jump = false;
        self.done = 0;
        self.skipped = 0;
    }
    pub fn install(&mut self, n: i32, l: Layout) {
        if std::env::var("NITRO_OCR_CACHE").as_deref() == Ok("0") {
            self.ocr.clear()
        }
        self.reset();
        while !self.ocr.is_empty()
            && self.ocr.values().map(|l| l.bytes()).sum::<usize>() + l.bytes() > 16 << 20
        {
            self.ocr.pop_first();
        }
        self.ocr.insert(n, Arc::new(l));
    }
    pub fn layout(&mut self, pdf: &mut Reader, i: i32) -> Option<Arc<Layout>> {
        if let Some(l) = self.ocr.get(&i).or_else(|| self.cache.get(&i)) {
            return Some(l.clone());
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
        let l = Arc::new(l);
        self.remember(i, l.clone());
        Some(l)
    }
    fn remember(&mut self, n: i32, l: Arc<Layout>) {
        if self.cache.contains_key(&n) || l.bytes() > 8 << 20 {
            return;
        }
        while self.used + l.bytes() > 8 << 20 || self.order.len() >= 4096 {
            let k = self.order.pop_front().unwrap();
            self.used -= self.cache.remove(&k).unwrap().bytes();
        }
        self.used += l.bytes();
        self.order.push_back(n);
        self.cache.insert(n, l);
    }
    pub fn start(&mut self, pdf: &Reader, n: i32) -> bool {
        let Some(term) =
            dialog(&["--inputbox", "Pesquisar texto", &self.term]).filter(|s| !s.trim().is_empty())
        else {
            return false;
        };
        self.live = false;
        self.query(pdf, n, term);
        true
    }
    pub fn query(&mut self, pdf: &Reader, n: i32, term: String) {
        self.reset();
        if term.is_empty() {
            return;
        }
        self.cancel = Default::default();
        let cancel = self.cancel.clone();
        let cache = self.cache.clone();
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
        let (tx, rx) = mpsc::sync_channel(6);
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _cleanup = Cleanup;
            let tx = tx;
            let mut previous = None;
            let mut full = doc.and_then(|d| crate::engine::Pdf::from_shared(d, false));
            for k in 0..count {
                let i = ((n as i64 + k as i64) % count as i64) as i32;
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let layout = ocr.get(&i).or_else(|| cache.get(&i)).cloned().or_else(|| {
                    (|| {
                        if external {
                            return crate::external::layout(file.as_ref()?, i);
                        }

                        let (p, local) = if let Some(s) = &source {
                            let mut page = s.page(i)?;
                            if let Some(old) = &previous {
                                page.share(old)
                            }
                            previous = Some(page);
                            (previous.as_mut()?, 0)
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
                    })()
                    .map(Arc::new)
                });
                let hits = layout.as_ref().map_or(0, |l| l.hits(&term, ignore));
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
                wake();
            }
            drop(tx);
        });
    }
    pub fn poll(&mut self) -> Option<i32> {
        let mut dest = None;
        for batch in 0..128 {
            let Some(rx) = &self.rx else { break };
            match rx.try_recv() {
                Ok(Page { n, layout, count }) => {
                    self.done += 1;
                    if batch == 127 {
                        wake()
                    }
                    if let Some(l) = layout {
                        if l.truncated {
                            self.skipped += 1
                        }
                        self.remember(n, l);
                    } else {
                        self.skipped += 1
                    }
                    if count > 0 {
                        self.total += count;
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
                    if !self.live && self.counts.is_empty() {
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
        let cur = self.active.filter(|v| v.0 == n);
        let target = if back {
            if let Some((_, i)) = cur.filter(|v| v.1 > 0) {
                (n, i - 1)
            } else {
                let (&p, &c) = self
                    .counts
                    .range(..=if cur.is_some() { n - 1 } else { n })
                    .next_back()
                    .or_else(|| self.counts.last_key_value())?;
                (p, c - 1)
            }
        } else {
            let i = cur.map_or(0, |v| v.1 + 1);
            if self.counts.get(&n).is_some_and(|c| i < *c) {
                (n, i)
            } else {
                (
                    *self
                        .counts
                        .range(n + 1..)
                        .next()
                        .or_else(|| self.counts.first_key_value())?
                        .0,
                    0,
                )
            }
        };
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
        let mut label = format!("  |  {} de {}", index, self.total);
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
pub fn fd() -> i32 {
    static FD: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *FD.get_or_init(|| unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) })
}
pub fn wake() {
    unsafe {
        libc::write(fd(), (&1u64 as *const u64).cast(), 8);
    }
}
pub struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {
        extern "C" {
            fn finish_fonts();
        }
        unsafe { finish_fonts() }
        wake();
    }
}
#[test]
fn jump_large() {
    let mut s = Search::default();
    s.counts.insert(5, 1_000_000);
    s.counts.insert(15, 2);
    s.active = Some((5, 999999));
    assert_eq!(s.step(5, false), Some(15));
    assert_eq!(s.step(15, true), Some(5));
    assert_eq!(s.active, Some((5, 999999)))
}
#[test]
fn reset_cancels() {
    let mut s = Search::default();
    let flag = s.cancel.clone();
    s.reset();
    assert!(flag.load(Ordering::Relaxed));
}
#[test]
fn ocr_multiple_pages() {
    let mut s = Search::default();
    s.install(1, Layout::default());
    s.install(2, Layout::default());
    assert_eq!(s.ocr.len(), 2)
}
#[test]
fn cache_reset() {
    let mut s = Search::default();
    s.remember(0, Arc::new(Layout::default()));
    s.reset();
    assert!(s.cache.contains_key(&0))
}
#[test]
fn empty_navigation() {
    assert_eq!(Search::default().step(0, true), None)
}
