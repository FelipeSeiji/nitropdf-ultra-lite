// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, reader::Reader};
use std::{
    fs::File,
    io::{self, Seek},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::Command,
};
#[derive(Clone, Debug, PartialEq)]
pub struct Identity {
    pub path: PathBuf,
    dev: u64,
    ino: u64,
    stamp: crate::lazy::Stamp,
}
impl Identity {
    pub fn read(path: &str) -> io::Result<Self> {
        Self::from(path, &File::open(path)?)
    }
    fn from(path: &str, file: &File) -> io::Result<Self> {
        let m = file.metadata()?;
        if !m.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            path: path.into(),
            dev: m.dev(),
            ino: m.ino(),
            stamp: crate::lazy::stamp(file)?,
        })
    }
    pub fn checked(&self) -> io::Result<File> {
        let path = self.path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let f = File::open(path)?;
        if Self::from(path, &f)? != *self {
            return Err(io::Error::other(
                "O arquivo mudou. Reabra antes de continuar.",
            ));
        }
        Ok(f)
    }
    fn snapshot(&self) -> io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = self.checked()?;
        let mut snap = File::options()
            .read(true)
            .write(true)
            .custom_flags(libc::O_TMPFILE)
            .mode(0o600)
            .open(std::env::temp_dir())?;
        let len = io::copy(&mut f, &mut snap)?;
        if len != self.stamp.0 || self.checked().is_err() {
            return Err(io::Error::other("Arquivo alterado durante a impressão"));
        }
        snap.rewind()?;
        Ok(snap)
    }
}
pub fn pages(raw: &str, total: i32) -> bool {
    !raw.is_empty()
        && raw.split(',').all(|part| {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            let num = |s: &str| {
                s.bytes()
                    .all(|c| c.is_ascii_digit())
                    .then(|| s.parse::<i32>().ok())
                    .flatten()
            };
            matches!((num(a),num(b)),(Some(i),Some(j)) if 1<=i&&i<=j&&j<=total)
        })
}
pub fn print(pdf: &Reader) {
    if pdf.protected || pdf.dirty {
        dialog(&["--msgbox","Salve as alterações com F3 antes de imprimir. PDFs protegidos não podem ser impressos aqui."]);
        return;
    }
    let Some(file) = pdf.saved.as_ref().or(pdf.original.as_ref()) else {
        return;
    };
    let mut options = vec![
        "--menu".to_owned(),
        "Escolha a impressora".into(),
        "0".into(),
        "Padrão do sistema".into(),
    ];
    let mut printers = Vec::new();
    if let Ok(out) = Command::new("lpstat")
        .args(["-p"])
        .env("LC_ALL", "C")
        .output()
    {
        for name in String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.strip_prefix("printer ")?.split_whitespace().next())
            .take(100)
        {
            printers.push(name.to_string());
            options.extend([printers.len().to_string(), name.to_string()]);
        }
    }
    let Some(i) = dialog(&options.iter().map(String::as_str).collect::<Vec<_>>())
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|i| *i <= printers.len())
    else {
        return;
    };
    let label = if pdf.saved.is_some() {
        "Cópia preenchida"
    } else {
        "Original"
    };
    let Some(choice) = dialog(&[
        "--menu",
        &format!("{label} — {}", file.path.display()),
        "1",
        "Página atual",
        "2",
        "Todas as páginas",
        "3",
        "Intervalo personalizado",
    ]) else {
        return;
    };
    let range = match choice.as_str() {
        "1" => (pdf.current + 1).to_string(),
        "2" => String::new(),
        "3" => {
            let Some(r) = dialog(&["--inputbox", "Páginas (exemplo 1,3-5)"]) else {
                return;
            };
            if !pages(&r, pdf.count) {
                dialog(&["--error", "Intervalo inválido."]);
                return;
            }
            r
        }
        _ => return,
    };
    let printer = if i == 0 {
        "Padrão do sistema"
    } else {
        &printers[i - 1]
    };
    let desc = if range.is_empty() { "todas" } else { &range };
    if dialog(&["--inputbox",&format!("{label} — {}\nImpressora — {printer}\nPáginas — {desc}\nDigite IMPRIMIR para confirmar.",file.path.display())]).as_deref()!=Some("IMPRIMIR"){return}
    let result = file.snapshot().and_then(|f| {
        let mut cmd = Command::new("lp");
        if i > 0 {
            cmd.args(["-d", printer]);
        }
        if !range.is_empty() {
            cmd.args(["-P", &range]);
        }
        let out = cmd.stdin(f).output()?;
        if !out.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ));
        }
        Ok(())
    });
    if let Err(e) = result {
        dialog(&["--error", &format!("Impressão interrompida. {e}")]);
    }
}
