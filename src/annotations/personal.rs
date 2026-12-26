// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, text::Rect};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};
#[derive(Default, Clone)]
pub(crate) struct Item {
    pub id: u128,
    pub page: i32,
    pub label: String,
    pub rects: Vec<Rect>,
}
impl Item {
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split('\t');
        let first = parts.next()?;
        let (id, page) = if let Some(id) = first.strip_prefix('@') {
            (id.parse().ok()?, parts.next()?)
        } else {
            (0, first)
        };
        let page: i32 = page.parse().ok()?;
        if !(0..i32::MAX).contains(&page) {
            return None;
        }
        let label = parts.next()?.replace(char::from(0), "�");
        let mut rects = Vec::new();
        for r in parts {
            let v = r
                .split(',')
                .map(str::parse::<f32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            if !v.iter().all(|n| n.is_finite()) {
                return None;
            }
            rects.push(v.try_into().ok()?)
        }
        Some(Self {
            id,
            page,
            label,
            rects,
        })
    }
}
#[derive(Default)]
pub struct Notes {
    path: Option<PathBuf>,
    pub(crate) items: Vec<Item>,
    pages: std::collections::HashMap<i32, Vec<Rect>>,
    undo: Vec<(Item, bool)>,
    redo: Vec<(Item, bool)>,
}
impl Notes {
    pub fn open(history: &Option<PathBuf>) -> Self {
        let path = history.as_ref().map(|p| p.with_extension("notes"));
        let mut n = Self {
            path,
            ..Default::default()
        };
        if let Some(path) = &n.path {
            if path.with_extension("ready").exists() {
                let _ = n.lock();
            }
        }
        let _ = n.refresh();
        n
    }
    fn lock(&self) -> io::Result<Option<fs::File>> {
        let Some(path) = &self.path else {
            return Ok(None);
        };
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(path.with_extension("lock"))?;
        file.lock()?;
        let ready = path.with_extension("ready");
        if ready.exists() {
            Self::read(&ready)?;
            fs::rename(ready, path)?;
        }
        Ok(Some(file))
    }
    pub fn snapshot(&self, n: i32) -> Self {
        let mut copy = Self::default();
        for i in n..n.saturating_add(9) {
            if let Some(page) = self.pages.get(&i) {
                copy.pages.insert(i, page.clone());
            }
        }
        copy
    }
    fn index(&mut self) {
        self.pages.clear();
        for v in &self.items {
            self.pages
                .entry(v.page)
                .or_default()
                .extend_from_slice(&v.rects)
        }
    }
    fn read(path: &std::path::Path) -> io::Result<Vec<Item>> {
        let mut items = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for (i, line) in fs::read_to_string(path)?.lines().enumerate() {
            let mut v = Item::parse(line).ok_or(io::ErrorKind::InvalidData)?;
            if v.id == 0 {
                v.id = i as u128 + 1
            }
            if !ids.insert(v.id) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            items.push(v)
        }
        Ok(items)
    }
    pub(crate) fn refresh(&mut self) -> io::Result<()> {
        if let Some(p) = &self.path {
            self.items = match Self::read(p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
                v => v?,
            };
            self.index()
        }
        Ok(())
    }
    fn apply(&mut self, item: &Item, add: bool) -> io::Result<()> {
        let _lock = self.lock()?;
        self.refresh()?;
        if add {
            if !self.items.iter().any(|v| v.id == item.id) {
                self.items.push(item.clone())
            }
        } else {
            self.items.retain(|v| v.id != item.id)
        }
        self.index();
        if let Some(path) = &self.path {
            if let Err(e) = self.save(path) {
                let _ = self.refresh();
                return Err(e);
            }
        }
        Ok(())
    }
    fn change(&mut self, item: Item, add: bool) {
        match self.apply(&item, add) {
            Ok(()) => {
                self.undo.push((item, add));
                self.redo.clear()
            }
            Err(e) => {
                dialog(&["--error", &format!("Falha ao atualizar notas — {e}")]);
            }
        }
    }
    pub fn undo(&mut self, redo: bool) {
        let stack = if redo { &mut self.redo } else { &mut self.undo };
        if let Some((item, add)) = stack.pop() {
            let ok = self.apply(&item, if redo { add } else { !add }).is_ok();
            if !ok {
                dialog(&["--error", "Falha ao atualizar notas"]);
            }
            (if redo == ok {
                &mut self.undo
            } else {
                &mut self.redo
            })
            .push((item, add))
        }
    }
    pub fn transfer(&mut self, import: bool) -> io::Result<()> {
        if import {
            if let Some(p) = dialog(&["--getopenfilename", ".", "*.notes"]) {
                for v in Self::read(p.as_ref())? {
                    if !self.items.iter().any(|a| a.id == v.id) {
                        self.apply(&v, true)?;
                        self.undo.push((v, true));
                        self.redo.clear()
                    }
                }
            }
        } else if let Some(p) = dialog(&["--getsavefilename", "notas.notes"]) {
            self.refresh()?;
            crate::save::publish(&p, |f| self.write(f))?
        }
        Ok(())
    }
    fn write(&self, mut f: impl Write) -> io::Result<()> {
        for item in &self.items {
            write!(
                f,
                "@{}\t{}\t{}",
                item.id,
                item.page,
                item.label.replace(['\t', '\r', '\n'], " ")
            )?;
            for [a, b, c, d] in &item.rects {
                write!(f, "\t{a},{b},{c},{d}")?
            }
            writeln!(f)?;
        }
        f.flush()
    }
    fn save(&self, path: &std::path::Path) -> io::Result<()> {
        let temp = path.with_extension("writing");
        if temp.exists() {
            fs::remove_file(&temp)?
        }
        let f = fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        let result = (|| {
            let mut f = io::BufWriter::new(f);
            self.write(&mut f)?;
            f.flush()?;
            f.get_ref().sync_all()?;
            let ready = path.with_extension("ready");
            fs::rename(&temp, &ready)?;
            fs::rename(ready, path)?;
            if let Some(parent) = path.parent() {
                if let Ok(dir) = fs::File::open(parent) {
                    let _ = dir.sync_all();
                }
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    pub fn add(&mut self, page: i32, kind: i32, selection: &str, marks: &[Rect]) {
        let prefix = if self.path.is_none() {
            "Só nesta sessão"
        } else {
            "Salvo localmente"
        };
        let (label, rects) = match kind {
            109 => (format!("Marcador • página {}", page + 1), vec![]),
            104 if selection.is_empty() => {
                dialog(&["--msgbox", "Selecione o texto antes de destacar."]);
                return;
            }
            104 => (format!("Destaque • página {}", page + 1), marks.to_vec()),
            _ => {
                let Some(v) = dialog(&["--inputbox", &format!("Nota — {prefix}")]) else {
                    return;
                };
                (
                    v,
                    if selection.is_empty() {
                        vec![]
                    } else {
                        marks.to_vec()
                    },
                )
            }
        };
        self.change(
            Item {
                id: unique(),
                page,
                label,
                rects,
            },
            true,
        );
    }
    pub fn page(&self, n: i32) -> &[Rect] {
        self.pages.get(&n).map_or(&[], Vec::as_slice)
    }
    pub fn count(&self, n: i32) -> usize {
        self.items.iter().filter(|v| v.page == n).count()
    }
    pub fn menu(&mut self) -> Option<i32> {
        let _ = self.refresh();
        if self.items.is_empty() {
            dialog(&[
                "--msgbox",
                "M cria um marcador, A adiciona uma nota e H destaca a seleção.",
            ]);
            return None;
        }
        let mut offset = 0;
        loop {
            let mut args = vec!["--menu".to_string(), "Marcadores e notas pessoais".into()];
            for (i, v) in self.items.iter().enumerate().skip(offset).take(100) {
                args.extend([
                    i.to_string(),
                    format!(
                        "Pág. {} — {}",
                        v.page + 1,
                        v.label.chars().take(120).collect::<String>()
                    ),
                ])
            }
            if offset > 0 {
                args.extend(["prev".to_string(), "Voltar".into()])
            }
            if offset + 100 < self.items.len() {
                args.extend(["next".to_string(), "Mais itens".into()])
            }
            let k = dialog(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
            match k.as_str() {
                "prev" => {
                    offset = offset.saturating_sub(100);
                    continue;
                }
                "next" => {
                    offset += 100;
                    continue;
                }
                _ => {}
            }
            let i = k.parse::<usize>().ok()?;
            let item = self.items.get(i)?;
            match dialog(&[
                "--menu",
                &format!("Página {} — {}", item.page + 1, item.label),
                "1",
                "Ir para página",
                "2",
                "Remover este item",
            ])
            .as_deref()
            {
                Some("1") => return Some(item.page),
                Some("2") => {
                    self.change(item.clone(), false);
                    return None;
                }
                _ => return None,
            }
        }
    }
}

fn unique() -> u128 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        << 64)
        | ((std::process::id() as u128) << 32)
        | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u128
}
#[test]
fn bad_rect() {
    assert!(Item::parse("1\tT\t1,2,3").is_none())
}
#[test]
fn nonfinite_rect() {
    assert!(Item::parse("1\tT\t1,NaN,2,3").is_none())
}
#[test]
fn negative_page() {
    assert!(Item::parse("-1\tT").is_none())
}
#[test]
fn explicit_id() {
    assert_eq!(Item::parse("@456\t1\tx").unwrap().id, 456)
}
#[test]
fn unique_ids() {
    assert_ne!(unique(), unique())
}
#[test]
fn tabs_in_labels() {
    let mut n = Notes::default();
    n.items.push(Item {
        label: "a\tb\nc".into(),
        ..Default::default()
    });
    let mut out = vec![];
    n.write(&mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "@0\t0\ta b c\n")
}
