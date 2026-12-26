// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{
    reader::Reader,
    search::{wake, Cleanup},
    text::Layout,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
    Arc,
};
pub struct Job<T> {
    rx: Receiver<T>,
    cancel: Arc<AtomicBool>,
}
impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl<T: Send + 'static> Job<T> {
    pub fn start(
        pdf: &Reader,
        run: impl FnOnce(&mut Reader, &dyn Fn(T) -> bool, &AtomicBool) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel(3);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let source = pdf.source.clone();
        let doc = source.is_none().then(|| pdf.doc.clone());
        let file = pdf.original.clone();
        let (count, turn, force, protected, current) = (
            pdf.count,
            pdf.turn,
            pdf.force_external,
            pdf.protected,
            pdf.current,
        );
        let images = pdf.images.as_ref().and_then(|v| v.duplicate());
        std::thread::spawn(move || {
            let _cleanup = Cleanup;
            let tx = tx;
            let Some(mut page) = (if let Some(s) = &source {
                s.page(current)
            } else {
                doc.and_then(|d| crate::engine::Pdf::from_shared(d, protected))
            }) else {
                return;
            };
            if source.is_none() {
                page.images = images
            }
            let mut p = Reader::from_pdf(page);
            p.current = current;
            p.count = count;
            p.turn = turn;
            p.force_external = force;
            p.original = file;
            p.source = source;
            run(
                &mut p,
                &|v| {
                    let ok = tx.send(v).is_ok();
                    wake();
                    ok
                },
                &flag,
            );
            drop(tx);
        });
        Self { rx, cancel }
    }
    pub fn poll(&self) -> Result<Option<T>, ()> {
        match self.rx.try_recv() {
            Ok(v) => Ok(Some(v)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            _ => Err(()),
        }
    }
}
pub type Ocr = Job<(i32, Option<Layout>)>;
pub fn scan(pdf: &Reader, n: i32, last: i32, lang: String, region: Option<[f32; 4]>) -> Ocr {
    Job::start(pdf, move |p, send, cancel| {
        for i in n..=last {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let result = p
                .load(i, &mut [0.; 2])
                .then(|| {
                    if last > n {
                        if let Some(l) = p.layout().filter(|l| !l.text.trim().is_empty()) {
                            return Some(l);
                        }
                    }
                    crate::external::ocr(p, &lang, cancel, region)
                })
                .flatten();
            if !send((i, result)) {
                break;
            }
        }
    })
}
