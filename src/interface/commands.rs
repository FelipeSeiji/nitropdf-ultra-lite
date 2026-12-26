// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::dialog;
use std::path::PathBuf;
pub const OPEN: i32 = 300015;
pub const RECENT: i32 = 300018;
pub const LIVE: i32 = 300006;
pub const UNDO: i32 = 300026;
pub const REDO: i32 = 300025;
pub const EXPORT: i32 = 300005;
pub const IMPORT: i32 = 300009;
pub const ESC: i32 = 65307;
pub const MENU: i32 = 100003;
pub const TOOLBAR: i32 = 300002;
pub const PRESENT: i32 = 65478;
pub const DROP: i32 = 400001;
pub fn menu() -> i32 {
    dialog(&[
        "--menu",
        "NitroPDF",
        "300015",
        "Abrir PDF",
        "300018",
        "Recentes",
        "300006",
        "Pesquisar",
        "105",
        "Miniaturas",
        "106",
        "Marcadores e notas",
        "300026",
        "Desfazer",
        "300025",
        "Refazer",
        "300005",
        "Exportar",
        "300009",
        "Importar notas",
        "79",
        "OCR por intervalo",
        "88",
        "OCR de região",
        "122",
        "Zoom de região",
        "83",
        "Sépia",
        "300002",
        "Barra de ferramentas",
        "65478",
        "Apresentação",
    ])
    .and_then(|s| s.parse().ok())
    .unwrap_or(0)
}
pub fn open(path: Option<String>) {
    if let Some(p) = path
        .and_then(|s| std::fs::canonicalize(s).ok())
        .filter(|p| p.is_file())
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(mut child) = std::process::Command::new(exe).arg(p).spawn() {
                std::thread::spawn(move || child.wait());
            }
        }
    }
}
pub fn recent(hist: &Option<PathBuf>, add: Option<&str>) -> Option<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = hist.as_ref()?.with_file_name("recent");
    let mut list = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect::<Vec<_>>();
    if let Some(path) = add {
        let p = std::fs::canonicalize(path).ok()?.to_str()?.to_owned();
        if p.contains(['\n', '\r']) {
            return None;
        }
        list.retain(|v| v != &p);
        list.insert(0, p);
        list.truncate(12);
        use std::io::Write;
        let mut f = std::fs::File::options()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(file)
            .ok()?;
        let _ = f.write_all(list.join("\n").as_bytes());
        return None;
    }
    let mut args = vec!["--menu".to_string(), "Documentos recentes".into()];
    for (i, v) in list.iter().enumerate() {
        args.extend([i.to_string(), v.clone()])
    }
    list.get(
        dialog(&args.iter().map(String::as_str).collect::<Vec<_>>())?
            .parse::<usize>()
            .ok()?,
    )
    .cloned()
}
pub fn sepia(out: &mut [u32]) {
    for p in out {
        let y = ((*p >> 16 & 255) * 77 + (*p >> 8 & 255) * 150 + (*p & 255) * 29) >> 8;
        *p = 0xff000000 | (y * 249 / 255) << 16 | (y * 237 / 255) << 8 | y * 207 / 255
    }
}
