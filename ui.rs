// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{
    dialog,
    reader::Reader,
    text::{bounds, rotate, Layout, Rect},
};
use std::{ffi::CString, path::PathBuf, rc::Rc};
extern "C" {
    pub fn fullscreen();
    pub fn cancel_frame();
    fn mouse(y: *mut i32) -> i32;
    fn copy_text(s: *const i8);
    fn progress(title: *const i8) -> i32;
}
pub fn pointer() -> [i32; 2] {
    let mut y = 0;
    let x = unsafe { mouse(&mut y) };
    [x, y]
}
pub fn copy(text: &str) {
    if text.len() > 240000 {
        dialog(&["--error", "Selecione um trecho menor que 240 kB."]);
        return;
    }
    if !text.is_empty() {
        let c = CString::new(text.replace('\0', "�")).unwrap();
        unsafe { copy_text(c.as_ptr()) }
    }
}
pub fn print(path: &str, pdf: &Reader) {
    if pdf.protected || pdf.dirty {
        dialog(&[
            "--msgbox",
            "Para imprimir, abra uma cópia salva e sem proteção.",
        ]);
        return;
    }
    if dialog(&[
        "--inputbox",
        "Imprimir o arquivo original inteiro na impressora padrão? Digite IMPRIMIR.",
    ])
    .as_deref()
        != Some("IMPRIMIR")
    {
        return;
    }
    let ok = std::fs::File::open(path)
        .and_then(|f| std::process::Command::new("lp").stdin(f).status())
        .is_ok_and(|s| s.success());
    if !ok {
        dialog(&[
            "--error",
            "Falha ao enviar à impressora. Confira o CUPS e o comando lp.",
        ]);
    }
}
pub fn history(path: &str) -> Option<PathBuf> {
    use std::{
        hash::{DefaultHasher, Hash, Hasher},
        os::unix::fs::DirBuilderExt,
    };
    if std::env::var("NITRO_HISTORY").as_deref() == Ok("0") {
        return None;
    }
    let mut key = DefaultHasher::new();
    std::fs::canonicalize(path).ok()?.hash(&mut key);
    let meta = std::fs::metadata(path).ok()?;
    meta.len().hash(&mut key);
    meta.modified().ok()?.hash(&mut key);
    let dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?
        .join("nitropdf");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .ok()?;
    Some(dir.join(format!("{:016x}", key.finish())))
}
pub fn read_pos(path: &Option<PathBuf>, total: i32) -> Option<[i32; 4]> {
    let v = std::fs::read_to_string(path.as_ref()?)
        .ok()?
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<i32>, _>>()
        .ok()?;
    let a: [i32; 4] = v.try_into().ok()?;
    ((0..total).contains(&a[0]) && (24..=768).contains(&a[3])).then_some(a)
}
pub fn write_pos(path: &Option<PathBuf>, n: i32, x: i32, y: i32, dpi: i32) {
    if let Some(p) = path {
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&tmp, format!("{n} {x} {y} {dpi}")).is_ok() {
            let _ = std::fs::rename(tmp, p);
        }
    }
}
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
type Job = (i32, Sender<Option<Layout>>);
fn worker(source: std::sync::Arc<crate::demand::Source>) -> Option<Sender<Job>> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("texto".into())
        .spawn(move || {
            while let Ok((i, reply)) = rx.recv() {
                let result = source.page(i).and_then(|mut p| {
                    if !p.load(0, &mut [0.; 2]) {
                        return None;
                    }
                    p.layout()
                });
                let _ = reply.send(result);
            }
        })
        .ok()?;
    Some(tx)
}
pub struct Search {
    jobs: Option<Sender<Job>>,
    cache: crate::cache::Cache<i32, Layout>,
    pub term: String,
    pub next: Option<(i32, usize)>,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            jobs: None,
            cache: crate::cache::Cache::new(2 << 20),
            term: String::new(),
            next: None,
        }
    }
}
impl Search {
    pub fn layout(&mut self, pdf: &mut Reader, i: i32) -> Option<Rc<Layout>> {
        if let Some(v) = self.cache.get(&i) {
            return Some(v);
        }
        let l = if i == pdf.current {
            pdf.layout()?
        } else if let Some(src) = &pdf.source {
            let mut p = src.page(i)?;
            if !p.load(0, &mut [0.; 2]) {
                return None;
            }
            p.layout()?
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
    pub fn find(&mut self, pdf: &mut Reader, n: i32, new: bool) -> Option<(i32, Vec<Rect>)> {
        if new || self.term.is_empty() {
            self.term = dialog(&["--inputbox", "Pesquisar texto"])?.to_lowercase();
            self.next = None;
        }
        let start = self.next.filter(|p| p.0 == n).map_or(0, |p| p.1);
        let mut skipped = 0;
        for j in 0..pdf.count.saturating_add((start > 0) as i32) {
            let i = ((n as i64 + j as i64) % pdf.count as i64) as i32;
            let title = CString::new(format!(
                "NitroPDF | Pesquisa {} / {} | Esc cancela",
                i + 1,
                pdf.count
            ))
            .unwrap();
            if unsafe { progress(title.as_ptr()) } != 0 {
                return None;
            }
            let layout = if let Some(cached) = self.cache.get(&i) {
                Some(cached)
            } else if let Some(source) = &pdf.source {
                if self.jobs.is_none() {
                    self.jobs = worker(source.clone());
                }
                if let Some(jobs) = &self.jobs {
                    let (tx, rx): (Sender<_>, Receiver<_>) = mpsc::channel();
                    jobs.send((i, tx)).ok()?;
                    loop {
                        match rx.recv_timeout(std::time::Duration::from_millis(16)) {
                            Ok(Some(l)) => {
                                let l = Rc::new(l);
                                self.cache.insert(i, l.clone(), l.bytes());
                                break Some(l);
                            }
                            Ok(None) | Err(RecvTimeoutError::Disconnected) => break None,
                            Err(RecvTimeoutError::Timeout) => {
                                if unsafe { progress(title.as_ptr()) } != 0 {
                                    return None;
                                }
                            }
                        }
                    }
                } else {
                    self.layout(pdf, i)
                }
            } else {
                self.layout(pdf, i)
            };
            let Some(l) = layout else {
                skipped += 1;
                continue;
            };
            if let Some((end, r)) = l.find(&self.term, if j == 0 { start } else { 0 }) {
                self.next = Some((i, end));
                return Some((i, r));
            }
        }
        dialog(&[
            "--msgbox",
            &format!("Texto não encontrado. Páginas que não puderam ser pesquisadas: {skipped}."),
        ]);
        None
    }
}
pub fn overlay(
    out: &mut [u32],
    w: i32,
    x: i32,
    y: i32,
    s: f32,
    pdf: &Reader,
    marks: &[Rect],
    selected: bool,
    dark: bool,
) {
    if dark {
        for p in out.iter_mut() {
            *p ^= 0xffffff
        }
    }
    let h = (out.len() / w as usize) as i32;
    for &[a, b, c, d] in marks {
        let [l, t, r, bot] = bounds(
            rotate([a, b], pdf.dim, pdf.rotation),
            rotate([c, d], pdf.dim, pdf.rotation),
        );
        let fx = |v: f32| ((v * s - x as f32).round() as i32).clamp(0, w);
        let fy = |v: f32| ((v * s - y as f32).round() as i32).clamp(0, h);
        for j in fy(t)..fy(bot) {
            for p in &mut out[(j * w + fx(l)) as usize..(j * w + fx(r)) as usize] {
                let color = if selected { 0x53bfff } else { 0xffdf00 };
                *p = 0xff000000 | ((*p & 0xfefefe) >> 1) + ((color & 0xfefefe) >> 1);
            }
        }
    }
}
