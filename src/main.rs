// SPDX-License-Identifier: AGPL-3.0-or-later
#[path = "render/cache.rs"]
mod cache;
#[cfg(test)]
mod checks;
#[path = "interface/commands.rs"]
mod commands;
#[path = "document/demand.rs"]
mod demand;
#[path = "render/engine.rs"]
mod engine;
#[path = "render/expand.rs"]
mod expand;
#[path = "document/export.rs"]
mod export;
#[path = "search/external.rs"]
mod external;
#[path = "document/files.rs"]
mod files;
#[path = "search/jobs.rs"]
mod jobs;
#[path = "document/lazy.rs"]
mod lazy;
#[path = "document/links.rs"]
mod links;
#[path = "interface/navigation.rs"]
mod navigation;
#[path = "annotations/personal.rs"]
mod personal;
#[path = "document/protected.rs"]
mod protected;
#[path = "document/reader.rs"]
mod reader;
#[path = "document/save.rs"]
mod save;
#[path = "search/search.rs"]
mod search;
#[path = "search/text.rs"]
mod text;
#[path = "interface/ui.rs"]
mod ui;
#[path = "render/vector.rs"]
mod vector;
#[path = "interface/views.rs"]
mod views;
use std::ffi::CString;
extern "C" {
    fn ask(args: *const *const i8, out: *mut u8, cap: i32) -> i32;
    fn ceilf(x: f32) -> f32;
    fn roundf(x: f32) -> f32;
}

extern "C" {
    fn start(count: i32) -> i32;
    fn pixels(w: i32, h: i32, b: *mut u32) -> *mut u32;
    fn show(
        buf: *const u32,
        w: i32,
        h: i32,
        left: i32,
        top: i32,
        clear: i32,
        shift: i32,
        title: *const i8,
    );
    fn toolbar();
    fn dropped() -> *const i8;
    fn watch_worker(fd: i32);
    fn event(w: *mut i32, h: *mut i32) -> i32;
    fn finish();
    fn ready(ms: i32) -> i32;
    fn caption(title: *const i8);
    fn page_labels(width: i32, height: i32, start: i32, num: i32, cols: i32, rows: i32);
    fn progress_bar(width: i32, height: i32, page: i32, count: i32);

}
fn dialog(args: &[&str]) -> Option<String> {
    dialog_raw(args).filter(|s| !s.is_empty())
}
fn dialog_raw(args: &[&str]) -> Option<String> {
    let all: Vec<_> = core::iter::once("kdialog")
        .chain(args.iter().copied())
        .map(|a| CString::new(a.replace('\0', "�")).unwrap())
        .collect();
    let mut av: Vec<_> = all.iter().map(|v| v.as_ptr()).collect();
    av.push(core::ptr::null());
    let mut bytes = [0u8; 8192];
    let n = unsafe { ask(av.as_ptr(), bytes.as_mut_ptr(), 8192) };
    if n < 0 {
        return None;
    }
    let text = core::str::from_utf8(&bytes[..n as usize])
        .ok()?
        .trim_end_matches('\n');
    Some(text.to_string())
}
fn main() {
    unsafe { entry() }
}
unsafe fn entry() {
    let mut args = std::env::args().skip(1);
    let mut file = args.next();
    let compat = file.as_deref() == Some("--compat");
    if compat {
        file = args.next();
    }
    let mut dpi = 96;
    if file.as_deref() == Some("-r") {
        dpi = args
            .next()
            .and_then(|x| x.parse::<i32>().ok())
            .unwrap_or(96)
            .clamp(24, 768);
        file = args.next();
    }
    let Some(path) = file.or_else(|| dialog(&["--getopenfilename", ".", "*.pdf"])) else {
        return;
    };
    let identity = files::Identity::read(&path).ok();
    let opened = if compat {
        reader::Reader::compatible(&path)
    } else {
        reader::Reader::open(&path)
    };
    let Some(mut pdf) = opened else {
        return;
    };
    if identity.as_ref().is_none_or(|v| v.checked().is_err()) {
        dialog(&["--error", "O arquivo mudou durante a abertura."]);
        return;
    }
    pdf.original = identity;
    pdf.force_external = !pdf.protected && std::env::var("NITRO_POPPLER").as_deref() == Ok("1");
    let total = start(pdf.count);
    if total < 1 {
        dialog(&[
            "--error",
            "Não foi possível abrir o documento. Verifique o formato, senha e sessão gráfica.",
        ]);
        std::process::exit(1)
    }
    let result = unsafe { app::run(&mut pdf, total, dpi, &path) };
    unsafe { finish() };
    if let Err(msg) = result {
        dialog(&["--error", msg]);
        std::process::exit(1)
    }
}
mod app;
use app::valid_size;
#[cfg(test)]
use app::zoom_anchor;
