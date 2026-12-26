// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, text::Rect};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};
#[derive(Default, Clone)]
struct Item {
    page: i32,
    label: String,
    rects: Vec<Rect>,
}
impl Item {
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split('\t');
        let page = parts.next()?.parse().ok()?;
        let label = parts.next()?.to_string();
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
        Some(Self { page, label, rects })
    }
}
#[derive(Default)]
pub struct Notes {
    path: Option<PathBuf>,
    items: Vec<Item>,
}
impl Notes {
    pub fn open(history: &Option<PathBuf>) -> Self {
        let path = history.as_ref().map(|p| p.with_extension("notes"));
        let items = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .filter_map(Item::parse)
            .collect();
        Self { path, items }
    }
    fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let temp = path.with_extension(format!("{}.new", std::process::id()));
        let f = fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        let result = (|| {
            let mut f = io::BufWriter::new(f);
            for item in &self.items {
                write!(
                    f,
                    "{}\t{}",
                    item.page,
                    item.label.replace(['\t', '\r', '\n'], " ")
                )?;
                for [a, b, c, d] in &item.rects {
                    write!(f, "\t{a},{b},{c},{d}")?
                }
                writeln!(f)?;
            }
            f.flush()?;
            f.get_ref().sync_all()?;
            fs::rename(&temp, path)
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
        self.items.push(Item { page, label, rects });
        if let Err(e) = self.save() {
            dialog(&[
                "--error",
                &format!("Alteração em memória. Falha ao gravar — {e}"),
            ]);
        }
    }
    pub fn page(&self, n: i32) -> Vec<Rect> {
        self.items
            .iter()
            .filter(|v| v.page == n)
            .flat_map(|v| v.rects.iter().copied())
            .collect()
    }
    pub fn count(&self, n: i32) -> usize {
        self.items.iter().filter(|v| v.page == n).count()
    }
    pub fn menu(&mut self) -> Option<i32> {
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
                    self.items.remove(i);
                    if let Err(e) = self.save() {
                        dialog(&[
                            "--error",
                            &format!("Não foi possível atualizar o arquivo — {e}"),
                        ]);
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }
}
