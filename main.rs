// SPDX-License-Identifier: AGPL-3.0-or-later
mod cache;
#[cfg(test)]
mod checks;
mod demand;
mod engine;
mod expand;
mod external;
mod files;
mod lazy;
mod links;
mod navigation;
mod personal;
mod protected;
mod reader;
mod save;
mod search;
mod text;
mod ui;
mod vector;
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
    mut total: i32,
    mut dpi: i32,
    path: &str,
) -> Result<(), &'static str> {
    let (mut ww, mut wh) = (1000, 800);
    let (mut n, mut loaded, mut x, mut y) = (0, -1, 0i32, 0i32);
    let mut size = [0.; 2];
    let mut buf = Vec::<u32>::new();
    let mut last: Option<((i32, f32, i32, i32, i32), i32, i32, i32)> = None;
    let mut search = search::Search::default();
    let mut history = if pdf.protected {
        None
    } else {
        ui::history(path)
    };
    let mut resume = ui::read_pos(&history, total);
    let mut notes = personal::Notes::open(&history);
    let (mut fit, mut width, mut dark, mut continuous, mut board, mut grid) =
        (false, false, false, false, false, false);
    if let Some([page, _, _, zoom, turn, mode, night, flow, spread, ignore]) = resume {
        n = page;
        pdf.turn = turn;
        dark = night == 1;
        continuous = flow == 1;
        board = spread == 1;
        search.ignore = ignore == 1;
        if !std::env::args().any(|s| s == "-r") {
            dpi = zoom;
            fit = mode == 1;
            width = mode == 2;
        }
    }
    let mut pan = None;
    let mut secondary = Vec::new();
    let mut extra_selection = Vec::new();
    let mut refresh = false;
    let mut check = std::time::Instant::now();
    let mut reload = std::env::var("NITRO_RELOAD").as_deref() == Ok("1");
    let mut board_dirty = true;
    let mut last_caption = String::new();
    let mut manual_reload = false;
    let mut marks: Vec<text::Rect> = vec![];
    let mut marked = -1;
    let mut selection = String::new();
    let mut drag = None;

    let mut bottom = false;
    let mut previous = 0;
    let mut last_good = None;

    let mut navigation = navigation::Navigation::default();

    let mut hit = false;
    loop {
        if manual_reload || (reload && check.elapsed().as_millis() >= 750) {
            check = std::time::Instant::now();
            let changed = pdf
                .original
                .as_ref()
                .is_some_and(|id| id.checked().is_err());
            if manual_reload || changed {
                if pdf.dirty || pdf.saved.is_some() && !manual_reload {
                    reload = false;
                    dialog(&["--msgbox","Recarga suspensa para preservar o formulário. Salve com F3 e use F5 para reabrir o original."]);
                } else if let Ok(id) = files::Identity::read(path) {
                    let next = if pdf.source.is_some() {
                        reader::Reader::open(path)
                    } else {
                        reader::Reader::compatible(path)
                    };
                    if let Some(mut next) = next.filter(|_| id.checked().is_ok()) {
                        next.original = Some(id);
                        next.turn = pdf.turn;
                        next.force_external = pdf.force_external && !next.protected;
                        total = next.count;
                        *pdf = next;
                        n = n.min(total - 1);
                        loaded = -1;
                        last = None;
                        board_dirty = true;
                        search = Default::default();
                        marks.clear();
                        secondary.clear();
                        extra_selection.clear();
                        selection.clear();
                        marked = -1;
                        last_good = None;
                        history = if pdf.protected {
                            None
                        } else {
                            ui::history(path)
                        };
                        notes = personal::Notes::open(&history);
                        resume = Some([n, x, y, dpi, 0, 0, 0, 0, 0, 0]);
                    } else {
                        reload = false
                    }
                } else if manual_reload {
                    dialog(&["--error", "Arquivo original indisponível."]);
                }
            }
            manual_reload = false;
        }
        if search.busy() {
            let before = search.status(total);
            if let Some(dest) = search.poll() {
                n = dest;
                hit = true;
                board = false;
                grid = false;
                selection.clear();
                refresh = true;
            }
            if before != search.status(total) && selection.is_empty() {
                refresh = true;
                if continuous {
                    last = None;
                }
            }
        }
        if loaded != n {
            board_dirty = true;
            refresh = true;
            extra_selection.clear();
            if marked != n {
                marks.clear();
                selection.clear();
                secondary.clear();
            }
            if !pdf.load(n, &mut size) || !valid_size(size) {
                hit = false;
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
            if let Some([_, sx, sy, ..]) = resume.take() {
                x = sx;
                y = sy;
            }
        }
        if refresh {
            if selection.is_empty() {
                let (current, others) = search.marks(pdf, n);
                if marks != current || secondary != others {
                    marks = current;
                    secondary = others;
                    marked = n;
                    last = None;
                }
            }
            refresh = false;
        }
        if board || grid {
            if board_dirty {
                let Some(frame) = views::board(pdf, &notes, n, ww, wh, grid, dark) else {
                    board = false;
                    grid = false;
                    loaded = -1;
                    last = None;
                    continue;
                };
                let title = CString::new(format!(
                    "NitroPDF | {} | {}–{} / {} | Clique para abrir • Esc para voltar",
                    if grid { "Miniaturas" } else { "Duas páginas" },
                    n + 1,
                    (n + if grid { 9 } else { 2 }).min(total),
                    total
                ))
                .unwrap();
                show(
                    frame.as_ptr() as *mut u32,
                    ww,
                    wh,
                    0,
                    0,
                    1,
                    0,
                    title.as_ptr(),
                );
                page_labels(
                    ww,
                    wh,
                    n,
                    total,
                    if grid { 3 } else { 2 },
                    if grid { 3 } else { 1 },
                );
                board_dirty = false;
                last = None;
                last_caption.clear();
            }
            last_good = Some([
                n,
                x,
                y,
                dpi,
                pdf.turn,
                if fit {
                    1
                } else if width {
                    2
                } else {
                    0
                },
                dark as i32,
                continuous as i32,
                board as i32,
                search.ignore as i32,
            ]);
            if (reload || search.busy()) && ready(50) == 0 {
                continue;
            }
            let k = event(&mut ww, &mut wh);
            let step = if grid { 9 } else { 2 };
            match k {
                113 => {
                    if !pdf.dirty
                        || dialog(&["--inputbox", "Digite SAIR para descartar alterações."])
                            .as_deref()
                            == Some("SAIR")
                    {
                        break;
                    } else {
                        board = false;
                        grid = false;
                    }
                }
                65307 => {
                    board = false;
                    grid = false;
                }
                105 => {
                    grid = !grid;
                    board = false;
                }
                50 => {
                    board = !board;
                    grid = false;
                }
                100 => dark = !dark,
                65480 => ui::fullscreen(),
                65472 => pdf.save(),
                110 | 32 | 65366 | 100005 | 65364 => {
                    if n + step < total {
                        n += step
                    }
                }
                112 | 65365 | 100004 | 65362 => n = (n - step).max(0),
                65360 => n = 0,
                65367 => n = (total - 1) / step * step,
                200001 | 200004 => {
                    let i = n + views::index(
                        ww,
                        wh,
                        if grid { 3 } else { 2 },
                        if grid { 3 } else { 1 },
                        ui::pointer(),
                    );
                    if i < total {
                        n = i;
                        board = false;
                        grid = false;
                    }
                }
                100001 => continue,
                _ => {}
            }
            board_dirty = true;
            continue;
        }
        let viewport = (wh - 4).max(1);
        let s = if width {
            ww as f32 / size[0]
        } else if fit {
            (ww as f32 / size[0]).min(viewport as f32 / size[1])
        } else {
            dpi as f32 / 72.
        };
        let (pw, ph) = (ceilf(size[0] * s) as i32, ceilf(size[1] * s) as i32);
        let flow = continuous && !fit;
        let (w, h) = (
            pw.min(ww).max(1),
            if flow && n + 1 < total {
                viewport
            } else {
                ph.min(viewport).max(1)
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
        if !split {
            pdf.release_adjacent();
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

        if let Some((prev, old_y, ow, oh)) = last {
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
            let mut ok = page.is_empty() || pdf.paint(page, w, x, y + row, s).is_some();
            if ok {
                ui::overlay(page, w, x, y + row, s, pdf, &notes.page(n), false, dark);
                ui::tint(page, w, x, y + row, s, pdf, &secondary, 0xffde69, false);
                ui::tint(
                    page,
                    w,
                    x,
                    y + row,
                    s,
                    pdf,
                    &marks,
                    if selection.is_empty() {
                        0xff9200
                    } else {
                        0x53bfff
                    },
                    false,
                );
            }
            if ok && !tail.is_empty() {
                tail.fill(0xff24292e);
                let mut dim = [0.; 2];
                if pdf.load(n + 1, &mut dim) && valid_size(dim) {
                    let offset = (y + row - ph - 8).max(0);
                    let start =
                        ((8 - (y + row - ph).max(0)).max(0) as usize * w as usize).min(tail.len());
                    let end = (start
                        + ((dim[1] * s).ceil() as usize).saturating_sub(offset as usize)
                            * w as usize)
                        .min(tail.len());
                    if end > start {
                        let part = &mut tail[start..end];
                        part.fill(u32::MAX);
                        if pdf.paint(part, w, x, offset, s).is_some() {
                            ui::overlay(
                                part,
                                w,
                                x,
                                offset,
                                s,
                                pdf,
                                &notes.page(n + 1),
                                false,
                                dark,
                            );
                            let (active, other) = search.marks(pdf, n + 1);
                            ui::overlay(part, w, x, offset, s, pdf, &other, false, false);
                            ui::overlay(part, w, x, offset, s, pdf, &active, false, false);
                            ui::overlay(part, w, x, offset, s, pdf, &extra_selection, true, false)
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
            show(
                ptr,
                w,
                h,
                (ww - w) / 2,
                (wh - h) / 2,
                clear as i32,
                shift,
                core::ptr::null(),
            );
            if buf.capacity() > w as usize * 128 {
                buf = Vec::new();
            }
        }
        previous = n;
        last_good = Some([
            n,
            x,
            y,
            dpi,
            pdf.turn,
            if fit {
                1
            } else if width {
                2
            } else {
                0
            },
            dark as i32,
            continuous as i32,
            0,
            search.ignore as i32,
        ]);
        let count = notes.count(n);
        let title = format!(
            "NitroPDF Ultra Lite {} [{}]  |  {} / {}  |  {} dpi{}{}{}{}{}  |  F1 ajuda  |  {}",
            env!("CARGO_PKG_VERSION"),
            pdf.mode(),
            n + 1,
            total,
            roundf(s * 72.) as i32,
            search.status(total),
            if count > 0 {
                format!("  |  J • {count}")
            } else {
                String::new()
            },
            if search.ignore {
                "  |  sem acentos"
            } else {
                ""
            },
            if reload { "  |  recarga" } else { "" },
            if pdf.dirty { "  |  *" } else { "" },
            path.rsplit('/').next().unwrap()
        );
        if title != last_caption {
            caption(CString::new(title.as_str()).unwrap().as_ptr());
            last_caption = title;
        }
        if (wh - h) / 2 >= 2 {
            progress_bar(ww, wh, n + 1, total)
        }

        last = Some((key, y, ww, wh));
        if (search.busy() || reload) && ready(if search.busy() { 20 } else { 500 }) == 0 {
            continue;
        }
        let k = event(&mut ww, &mut wh);
        if matches!(
            k,
            110 | 112 | 32 | 65360..=65367 | 100004 | 100005 | 103 | 98
        ) {
            search.manual();
        }

        if k == 2 {
            last = None;
        }
        match k {
            65480 => ui::fullscreen(),
            65474 => manual_reload = true,
            108 => reload = !reload,
            119 => {
                width = !width;
                fit = false;
                last = None;
            }
            105 | 50 => {
                grid = k == 105;
                board = k == 50;
                board_dirty = true;
                search.manual();
            }
            109 | 97 | 104 => {
                if !extra_selection.is_empty() && k != 109 {
                    dialog(&["--msgbox", "Destaque uma página por vez."]);
                    continue;
                }
                notes.add(n, k, &selection, &marks);
                if k == 104 {
                    selection.clear();
                    marks.clear();
                }
                last = None;
            }
            106 => {
                if let Some(i) = notes.menu().filter(|i| (0..total).contains(i)) {
                    n = i;
                    y = 0;
                }
                last = None;
            }
            111 => {
                if pdf.protected {
                    dialog(&["--msgbox", "OCR indisponível em documentos protegidos."]);
                    continue;
                }
                extra_selection.clear();
                if let Some(l) = external::ocr(pdf) {
                    selection = l.text.clone();
                    marks = l.all();
                    marked = n;
                    secondary.clear();
                    search.install(n, l);
                    last = None;
                    dialog(&[
                        "--msgbox",
                        "Texto reconhecido nesta página. Ctrl+C copia e / pesquisa.",
                    ]);
                } else {
                    dialog(&[
                        "--error",
                        "Sem texto reconhecido. Verifique Tesseract e o idioma NITRO_OCR_LANG.",
                    ]);
                }
            }
            117 => {
                extra_selection.clear();
                search.ignore = !search.ignore;
                search.reset();
                secondary.clear();
                marks.clear();
                selection.clear();
                last = None;
            }
            100002 => pan = Some(ui::pointer()),
            200002 => pan = None,
            200003 => {
                if let Some([px, py]) = pan {
                    let [a, b] = ui::pointer();
                    x += px - a;
                    y += py - b;
                    pan = Some([a, b]);
                }
            }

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
            300016 => files::print(pdf),
            300003 => ui::copy(&selection),
            300001 => {
                extra_selection.clear();
                if let Some(l) = search.layout(pdf, n) {
                    selection = l.text.clone();
                    marks = l.all();
                    marked = n;
                    last = None;
                }
            }
            100001 => drag = Some(ui::pointer()),
            200001 | 200004 => {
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
                extra_selection.clear();
                let top = (wh - h) / 2;
                if split && (a[1] + y - top >= ph + 8) != (b[1] + y - top >= ph + 8) {
                    let (first, lastpt) = if a[1] < b[1] { (a, b) } else { (b, a) };
                    let p = pos(first);
                    let left = search.layout(pdf, n).and_then(|l| l.edge(p, true));
                    let mut dim = [0.; 2];
                    if pdf.load(n + 1, &mut dim) {
                        let point = text::rotate(
                            [
                                (lastpt[0] - (ww - w) / 2 + x) as f32 / s,
                                (lastpt[1] + y - top - ph - 8) as f32 / s,
                            ],
                            dim,
                            (360 - pdf.rotation) % 360,
                        );
                        let right = search.layout(pdf, n + 1).and_then(|l| l.edge(point, false));
                        if let (Some((a, r)), Some((b, t))) = (left, right) {
                            selection = format!("{a}\n{b}");
                            marks = r;
                            extra_selection = t;
                            marked = n;
                        }
                    }
                    if !pdf.load(n, &mut size) {
                        loaded = -1
                    }
                    continue;
                }
                if split && b[1] + y - top >= ph {
                    n += 1;
                    continue;
                }
                if (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 4 {
                    if k == 200004 {
                        let point = pos(b);
                        if let Some((v, r)) = search.layout(pdf, n).and_then(|l| l.word(point)) {
                            selection = v;
                            marks = r;
                            marked = n;
                        }
                    } else if let Some(i) = pdf.link(pos(b)) {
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
            65307 if !marks.is_empty() || !search.term.is_empty() => {
                search.reset();
                secondary.clear();
                extra_selection.clear();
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
                let [mx, my] = if k >= 100100 {
                    ui::pointer()
                } else {
                    [ww / 2, wh / 2]
                };
                let target = dpi as f32 / 72.;
                let new_w = ((size[0] * target).ceil() as i32).min(ww);
                let new_h = if continuous && n + 1 < total {
                    viewport
                } else {
                    ((size[1] * target).ceil() as i32).min(viewport)
                };
                x = zoom_anchor(x, mx, ww, w, new_w, ratio);
                y = zoom_anchor(y, my, wh, h, new_h, ratio);
                fit = false;
                width = false;
            }
            102 => {
                fit = !fit;
                width = false;
            }
            103 => {
                if let Some(v) = dialog(&["--inputbox", "Ir para página"]) {
                    if let Ok(i) = v.parse::<i32>() {
                        if i >= 1 && i <= total {
                            n = i - 1
                        }
                    }
                }
            }
            47 | 114 | 82 => {
                if k == 47 || search.term.is_empty() {
                    search.start(pdf, n);
                    marks.clear();
                    secondary.clear();
                    selection.clear();
                    extra_selection.clear();
                    last = None;
                } else if let Some(i) = search.step(n, k == 82) {
                    n = i;
                    refresh = true;
                    hit = true;
                    selection.clear();
                    extra_selection.clear();
                    last = None;
                }
            }
            65470 => {
                dialog(&[
                    "--msgbox",
                    "N / P • página    G • ir para    B • sumário    V • rolagem contínua
Botão central • arrastar    Ctrl + roda • zoom no cursor
F • ajustar    W • largura    0 • 96 dpi    T • girar    D • inverter
I • miniaturas    2 • duas páginas    F11 • tela cheia
/ • pesquisar    R / Shift+R • avançar / voltar    U • ignorar acentos
Arrastar • selecionar    Duplo clique • palavra    Ctrl+A • página
Ctrl+C • copiar    O • OCR opcional    Ctrl+P • imprimir
M • marcador    H • destacar    A • nota    J • itens pessoais
F2 • editar    F3 • salvar cópia    F5 • recarregar    L • recarga automática
Esc • cancelar ou sair    Q • sair",
                ]);
            }
            _ => {}
        }
    }
    if let Some(state) = last_good {
        ui::write_pos(&history, state);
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

fn zoom_anchor(scroll: i32, pointer: i32, window: i32, old: i32, new: i32, ratio: f32) -> i32 {
    (((scroll + pointer - (window - old) / 2) as f32 * ratio).round() as i32)
        .saturating_sub(pointer - (window - new) / 2)
}
