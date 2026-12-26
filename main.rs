// SPDX-License-Identifier: AGPL-3.0-or-later
mod cache;
mod demand;
mod engine;
mod expand;
mod lazy;
mod links;
mod navigation;
mod protected;
mod reader;
mod save;
mod text;
mod ui;
mod vector;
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
    fn event(w: *mut i32, h: *mut i32) -> i32;
    fn finish();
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
    let opened = if compat {
        reader::Reader::compatible(&path)
    } else {
        reader::Reader::open(&path)
    };
    let Some(mut pdf) = opened else {
        return;
    };
    let total = start(pdf.count);
    if total < 1 {
        dialog(&[
            "--error",
            "Não foi possível abrir o documento. Verifique o formato, senha e sessão X11.",
        ]);
        std::process::exit(1)
    }
    let result = unsafe { run(&mut pdf, total, dpi, &path) };
    unsafe { finish() };
    if let Err(msg) = result {
        dialog(&["--error", msg]);
        std::process::exit(1)
    }
}
unsafe fn run(
    pdf: &mut reader::Reader,
    total: i32,
    mut dpi: i32,
    path: &str,
) -> Result<(), &'static str> {
    let (mut ww, mut wh) = (1000, 800);
    let (mut n, mut loaded, mut x, mut y) = (0, -1, 0i32, 0i32);
    let mut size = [0.; 2];
    let mut buf = Vec::<u32>::new();
    let mut last: Option<((i32, f32, i32, i32, i32), i32, i32, i32)> = None;
    let mut search = ui::Search::default();
    let history = if pdf.protected {
        None
    } else {
        ui::history(path)
    };
    let mut resume = ui::read_pos(&history, total);
    if let Some([page, _, _, zoom]) = resume {
        n = page;
        if !std::env::args().any(|s| s == "-r") {
            dpi = zoom;
        }
    }
    let mut marks: Vec<text::Rect> = vec![];
    let mut marked = -1;
    let mut selection = String::new();
    let mut drag = None;
    let mut continuous = false;
    let mut dark = false;
    let mut bottom = false;
    let mut previous = 0;
    let mut last_good = None;

    let mut navigation = navigation::Navigation::default();
    let mut fit = false;
    let mut hit = false;
    loop {
        if loaded != n {
            if marked != n {
                marks.clear();
                selection.clear();
                search.next = None;
            }
            if !pdf.load(n, &mut size) || !valid_size(size) {
                last = None;
                loaded = -1;
                resume = None;
                if !recover(pdf, path, &mut n, previous, total) {
                    break;
                }
                continue;
            }
            loaded = n;
            x = 0;
            y = 0;
            if let Some([_, sx, sy, _]) = resume.take() {
                x = sx;
                y = sy;
            }
        }
        let s = if fit {
            (ww as f32 / size[0]).min(wh as f32 / size[1])
        } else {
            dpi as f32 / 72.
        };
        let (pw, ph) = (ceilf(size[0] * s) as i32, ceilf(size[1] * s) as i32);
        let flow = continuous && !fit;
        let (w, h) = (
            pw.min(ww).max(1),
            if flow && n + 1 < total {
                wh
            } else {
                ph.min(wh).max(1)
            },
        );
        if bottom {
            y = if flow {
                (ph - 96).max(0)
            } else {
                (ph - h).max(0)
            };
            bottom = false;
        }
        if hit {
            hit = false;
            if let Some(&[a, b, _, _]) = marks.first() {
                let [a, b] = text::rotate([a, b], pdf.dim, pdf.rotation);
                x = ((a * s) as i32).saturating_sub(w / 3);
                y = ((b * s) as i32).saturating_sub(h / 3);
            }
        }

        x = x.clamp(0, (pw - w).max(0));
        let max_y = if flow && n + 1 < total {
            ph - 1
        } else {
            (ph - h).max(0)
        };
        y = y.clamp(0, max_y);
        let split = flow && y + h > ph;
        if split {
            last = None;
        }
        let key = (n, s, w, h, x);
        let len = w as usize * h as usize;
        if len > 33554432 {
            dialog(&["--error", "Reduza o tamanho da janela para continuar."]);
            match event(&mut ww, &mut wh) {
                65472 => pdf.save(),
                113 | 65307 if !pdf.dirty => break,
                _ => {}
            }
            continue;
        }
        // The X window holds the visible rows. Keep only a small scratch strip.
        let mut shift = 0;
        let mut clear = true;
        let mut update_title = true;
        if let Some((prev, old_y, ow, oh)) = last {
            update_title = prev.0 != n || prev.1 != s;
            clear = ow != ww || oh != wh || prev.2 != w || prev.3 != h;
            if !clear && prev == key {
                shift = (y - old_y).clamp(-h, h);
            }
        }
        let rows = if shift == 0 { h } else { shift.abs() };
        let row = if shift > 0 { h - rows } else { 0 };
        if last.is_none() || shift != 0 || clear || last.unwrap().0 != key {
            let needed = w as usize * rows as usize;
            // Reserve a private buffer only if XShm is unavailable.
            let mut ptr = pixels(w, rows, core::ptr::null_mut());
            if ptr.is_null() {
                buf.reserve_exact(needed);
                ptr = buf.as_mut_ptr();
            }
            ptr.write_bytes(255, needed);
            let out = std::slice::from_raw_parts_mut(ptr, needed);
            let first = (ph - y - row).min(rows).max(0) as usize * w as usize;
            let (page, tail) = out.split_at_mut(first);
            let mut ok = pdf.paint(page, w, x, y + row, s).is_some();
            if ok {
                ui::overlay(
                    page,
                    w,
                    x,
                    y + row,
                    s,
                    pdf,
                    &marks,
                    !selection.is_empty(),
                    dark,
                );
            }
            if ok && !tail.is_empty() {
                tail.fill(0xff24292e);
                let mut dim = [0.; 2];
                if pdf.load(n + 1, &mut dim) && valid_size(dim) {
                    let start = (8 * w as usize).min(tail.len());
                    let end = (start + ((dim[1] * s).ceil() as usize) * w as usize).min(tail.len());
                    if end > start {
                        let part = &mut tail[start..end];
                        part.fill(u32::MAX);
                        if pdf.paint(part, w, x, 0, s).is_some() {
                            ui::overlay(part, w, x, 0, s, pdf, &[], false, dark)
                        } else {
                            part.fill(0xff303030)
                        }
                    }
                }
                ok = pdf.load(n, &mut size);
            }
            if !ok {
                ui::cancel_frame();
                last = None;
                loaded = -1;
                if !recover(pdf, path, &mut n, previous, total) {
                    break;
                }
                continue;
            }
            let title = update_title.then(|| {
                CString::new(format!(
                    "NitroPDF Ultra Lite {} [{}]  |  {} / {}  |  {} dpi  |  F1 ajuda  |  {}",
                    env!("CARGO_PKG_VERSION"),
                    pdf.mode(),
                    n + 1,
                    total,
                    roundf(s * 72.) as i32,
                    path.rsplit('/').next().unwrap()
                ))
                .unwrap()
            });
            show(
                ptr,
                w,
                h,
                (ww - w) / 2,
                (wh - h) / 2,
                clear as i32,
                shift,
                title.as_ref().map_or(core::ptr::null(), |t| t.as_ptr()),
            );
            if buf.capacity() > w as usize * 128 {
                buf = Vec::new();
            }
        }
        previous = n;
        last_good = Some((n, x, y, dpi));
        last = if split { None } else { Some((key, y, ww, wh)) };
        let k = event(&mut ww, &mut wh);
        if k == 2 {
            last = None;
        }
        match k {
            65480 => ui::fullscreen(),
            100 => {
                dark = !dark;
                last = None;
            }
            118 => {
                continuous = !continuous;
                fit = false;
                last = None;
            }
            116 => {
                pdf.turn = (pdf.turn + 90) % 360;
                loaded = -1;
                last = None;
            }
            98 => {
                if let Some(i) = pdf.outline() {
                    if (0..total).contains(&i) {
                        n = i;
                        y = 0;
                    }
                }
            }
            300016 => ui::print(path, pdf),
            300003 => ui::copy(&selection),
            300001 => {
                if let Some(l) = search.layout(pdf, n) {
                    selection = l.text.clone();
                    marks = l.all();
                    marked = n;
                    last = None;
                }
            }
            100001 => drag = Some(ui::pointer()),
            200001 => {
                let Some(a) = drag.take() else { continue };
                let b = ui::pointer();
                let pos = |[mx, my]: [i32; 2]| {
                    text::rotate(
                        [
                            (mx - (ww - w) / 2 + x) as f32 / s,
                            (my - (wh - h) / 2 + y) as f32 / s,
                        ],
                        size,
                        (360 - pdf.rotation) % 360,
                    )
                };
                marks.clear();
                selection.clear();
                last = None;
                if split && b[1] + y >= ph {
                    n += 1;
                    continue;
                }
                if (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 4 {
                    if let Some(i) = pdf.link(pos(b)) {
                        n = i;
                        y = 0;
                    }
                } else {
                    let (a, b) = (pos(a), pos(b));
                    if let Some((v, r)) = search.layout(pdf, n).and_then(|l| l.select(a, b)) {
                        marks = r;
                        selection = v;
                        marked = n;
                    }
                }
            }
            65307 if !marks.is_empty() => {
                marks.clear();
                selection.clear();
                last = None;
            }

            113 | 65307 => {
                if !pdf.dirty||dialog(&["--inputbox","Alterações não salvas. Digite SAIR para descartar ou cancele e pressione F3."]).as_deref()==Some("SAIR"){break}
            }
            65471 => {
                pdf.edit();
                last = None;
            }
            65472 => pdf.save(),
            110 | 32 | 65366 | 100009 => {
                n = n.saturating_add(navigation.batch(k, 64)).min(total - 1)
            }
            112 | 65365 | 100008 => n = (n - navigation.batch(k, 64)).max(0),
            65360 => n = 0,
            65367 => n = total - 1,
            65362 | 100004 => {
                if y == 0 {
                    bottom = n > 0;
                    n = (n - 1).max(0)
                } else {
                    y -= 96 * navigation.batch(k, 1 + (y - 1) / 96)
                }
            }
            65364 | 100005 => {
                if y >= max_y || (flow && y + 96 >= ph) {
                    n = (n + 1).min(total - 1)
                } else {
                    y += 96 * navigation.batch(k, if flow { 1 } else { 1 + (max_y - y - 1) / 96 })
                }
            }
            65361 | 100006 => x -= 120 * navigation.batch(k, 64),
            65363 | 100007 => x += 120 * navigation.batch(k, 64),
            43 | 61 | 45 | 100104 | 100105 | 48 => {
                dpi = if k == 48 {
                    96
                } else {
                    roundf(s * 72. * if k == 45 || k == 100105 { 0.8 } else { 1.25 }) as i32
                }
                .clamp(24, 768);
                let ratio = dpi as f32 / (72. * s);
                x = ((x + w / 2) as f32 * ratio) as i32 - ww / 2;
                y = ((y + h / 2) as f32 * ratio) as i32 - wh / 2;
                fit = false;
            }
            102 => fit = !fit,
            103 => {
                if let Some(v) = dialog(&["--inputbox", "Ir para página"]) {
                    if let Ok(i) = v.parse::<i32>() {
                        if i >= 1 && i <= total {
                            n = i - 1
                        }
                    }
                }
            }
            47 | 114 => {
                last = None;
                if let Some((i, r)) = search.find(pdf, n, k == 47) {
                    marks = r;
                    marked = i;
                    selection.clear();
                    hit = true;
                    n = i;
                }
            }
            65470 => {
                dialog(&[
                    "--msgbox",
                    "N / P ou PgDown / PgUp   •   mudar página
Setas ou roda   •   rolar     V   •   rolagem contínua
+ / − ou Ctrl + roda   •   zoom      F   •   ajustar      0   •   96 dpi
G   •   ir à página      Home / End   •   início / fim
B   •   marcadores      T   •   girar      D   •   inverter cores
/   •   pesquisar      R   •   próxima ocorrência      Esc   •   cancelar
Arrastar   •   selecionar      Ctrl+A   •   página      Ctrl+C   •   copiar
F2   •   editar      F3   •   salvar cópia      Ctrl+P   •   imprimir original
F11   •   tela cheia      Q   •   sair",
                ]);
            }
            _ => {}
        }
    }
    if let Some((i, x, y, z)) = last_good {
        ui::write_pos(&history, i, x, y, z);
    }
    Ok(())
}
fn valid_size(size: [f32; 2]) -> bool {
    size.iter()
        .all(|a| a.is_finite() && *a > 0. && *a <= 10000000.)
}
fn recover(pdf: &mut reader::Reader, path: &str, n: &mut i32, prev: i32, total: i32) -> bool {
    loop {
        let prompt = format!(
            "Não foi possível exibir a página {}. Verifique se o arquivo mudou. {}",
            *n + 1,
            if pdf.dirty {
                "Há alterações pendentes."
            } else {
                ""
            }
        );
        let action = dialog(&[
            "--menu",
            &prompt,
            "1",
            "Voltar à última página exibida",
            "2",
            "Avançar",
            "3",
            "Página anterior",
            "4",
            "Salvar uma cópia das alterações",
            "5",
            "Abrir original em outra janela no modo integral",
            "6",
            "Sair",
        ]);
        match action.as_deref() {
            Some("1") => {
                *n = prev;
                return true;
            }
            Some("2") if *n + 1 < total => {
                *n += 1;
                return true;
            }
            Some("3") if *n > 0 => {
                *n -= 1;
                return true;
            }
            Some("4") => pdf.save(),
            Some("5") => {
                if std::env::current_exe()
                    .and_then(|exe| {
                        std::process::Command::new(exe)
                            .args(["--compat", path])
                            .spawn()
                    })
                    .is_ok()
                {
                    if !pdf.dirty {
                        return false;
                    }
                } else {
                    dialog(&["--error", "Falha ao abrir outra janela."]);
                }
            }
            Some("6") | None => {
                if !pdf.dirty
                    || dialog(&["--inputbox", "Digite SAIR para descartar as alterações."])
                        .as_deref()
                        == Some("SAIR")
                {
                    return false;
                }
            }
            _ => {}
        }
    }
}
