// SPDX-License-Identifier: AGPL-3.0-or-later
mod demand;
mod engine;
mod expand;
mod lazy;
mod navigation;
mod protected;
mod reader;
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
    let all: Vec<_> = core::iter::once("kdialog")
        .chain(args.iter().copied())
        .map(|a| CString::new(a).unwrap())
        .collect();
    let mut av: Vec<_> = all.iter().map(|v| v.as_ptr()).collect();
    av.push(core::ptr::null());
    let mut bytes = [0u8; 8192];
    let n = unsafe { ask(av.as_ptr(), bytes.as_mut_ptr(), 8192) };
    if n <= 0 {
        return None;
    }
    let text = core::str::from_utf8(&bytes[..n as usize])
        .ok()?
        .trim_end_matches('\n');
    (!text.is_empty()).then(|| text.to_string())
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
        if !compat {
            dialog(&["--error","Não foi possível abrir sob demanda. Para PDFs protegidos ou incompatíveis, use --compat (leitura integral)."]);
        }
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
    let mut term = String::new();
    let mut navigation = navigation::Navigation::default();
    let mut fit = false;
    let mut hit: Option<[f32; 2]> = None;
    'viewer: loop {
        if loaded != n {
            if !pdf.load(n, &mut size)
                || size
                    .iter()
                    .any(|a| !a.is_finite() || *a <= 0. || *a > 10000000.)
            {
                return Err("Página inválida ou arquivo alterado. Para leitura integral, reabra com --compat.");
            }
            loaded = n;
            x = 0;
            y = 0;
        }
        let s = if fit {
            (ww as f32 / size[0]).min(wh as f32 / size[1])
        } else {
            dpi as f32 / 72.
        };
        let (pw, ph) = (ceilf(size[0] * s) as i32, ceilf(size[1] * s) as i32);
        let (w, h) = (pw.min(ww).max(1), ph.min(wh).max(1));
        if let Some([a, b]) = hit.take() {
            x = (a * s) as i32 - w / 3;
            y = (b * s) as i32 - h / 3;
        }
        x = x.clamp(0, (pw - w).max(0));
        y = y.clamp(0, (ph - h).max(0));
        let key = (n, s, w, h, x);
        let len = w as usize * h as usize;
        if len > 33554432 {
            return Err("Janela grande demais.");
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
            if pdf
                .paint(
                    std::slice::from_raw_parts_mut(ptr, needed),
                    w,
                    x,
                    y + row,
                    s,
                )
                .is_none()
            {
                return Err("Conteúdo de página não suportado pelo motor 1.0.0.");
            }
            let title = update_title.then(|| {
                CString::new(format!(
                    "NitroPDF Ultra Lite 1.0.0 [{}]  |  {} / {}  |  {} dpi  |  F1 ajuda  |  {}",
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
        last = Some((key, y, ww, wh));
        let k = event(&mut ww, &mut wh);
        if k == 2 {
            last = None;
        }
        match k {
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
                    n = (n - 1).max(0)
                } else {
                    y -= 96 * navigation.batch(k, 1 + (y - 1) / 96)
                }
            }
            65364 | 100005 => {
                if y + h >= ph {
                    n = (n + 1).min(total - 1)
                } else {
                    y += 96 * navigation.batch(k, 1 + (ph - h - y - 1) / 96)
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
                if k == 47 || term.is_empty() {
                    let Some(v) = dialog(&["--inputbox", "Pesquisar texto"]) else {
                        continue;
                    };
                    term = v.to_lowercase();
                }

                let mut xy = [0.; 2];
                for j in 0..total {
                    let i =
                        (n as i64 + j as i64 + (k == 114) as i64).rem_euclid(total as i64) as i32;
                    let Some(found) = pdf.find_lowercase(i, &term, &mut xy) else {
                        dialog(&["--error", "Falha ao ler uma página durante a pesquisa."]);
                        continue 'viewer;
                    };
                    if found {
                        hit = Some(xy);
                        n = i;
                        break;
                    }
                }
                if hit.is_none() {
                    dialog(&["--msgbox", "Texto não encontrado."]);
                }
            }
            65470 => {
                dialog(&["--msgbox","N / P ou PgDown / PgUp   •   mudar página\nSetas ou roda   •   rolar\n+ / − ou Ctrl + roda   •   zoom\nF   •   ajustar à janela      0   •   96 dpi\nG   •   ir à página      Home / End   •   início / fim\n/   •   pesquisar      R   •   próxima página com resultado\nF2 editar campos   •   F3 salvar cópia\nQ ou Esc   •   sair"]);
            }
            _ => {}
        }
    }
    Ok(())
}
