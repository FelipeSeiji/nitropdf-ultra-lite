// SPDX-License-Identifier: AGPL-3.0-or-later
#[link(name = "libX11.so.6", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libXext.so.6", kind = "dylib", modifiers = "+verbatim")]
#[link(name = "libfreetype.so.6", kind = "dylib", modifiers = "+verbatim")]
extern "C" {}
mod codecs;
pub(crate) mod ft;
mod jp;
mod sdl;
mod tif;
pub(crate) use codecs::*;
use ft::*;
use sdl::{SDL_Event, SDL_Window, Sdl};
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    mem::zeroed,
    ptr::{null, null_mut},
};
use x11::{xlib::*, xshm::*};
mod wayland;
mod xwindow;

// Display handles and native image buffers belong exclusively to the UI thread.
// Font state is independent in each rendering worker.
thread_local! {
 static SCREEN:RefCell<Screen>=RefCell::new(Screen::default());
 static LIB:Cell<FT_Library>=const{Cell::new(null_mut())};
}
#[derive(Default)]
struct Screen {
    d: *mut Display,
    win: Window,
    gc: GC,
    quit: Atom,
    sender: Window,
    shm: bool,
    segment: Option<Box<XShmSegmentInfo>>,
    image: *mut XImage,
    clip: Option<CString>,
    file: Option<CString>,
    x: i32,
    y: i32,
    click: (u64, i32, i32),
    worker: Option<i32>,
    way: Option<Way>,
}
struct Way {
    api: Sdl,
    window: *mut SDL_Window,
    pending: SDL_Event,
    library: FT_Library,
    face: FT_Face,
}
fn screen<R>(f: impl FnOnce(&mut Screen) -> R) -> R {
    SCREEN.with_borrow_mut(f)
}
pub(crate) unsafe fn ask(args: *const *const i8, out: *mut u8, cap: i32) -> i32 {
    use std::os::unix::ffi::OsStrExt;
    let picker = std::env::current_exe().ok().map(|p| p.with_file_name("nitro-dialog"));
    let file_open = !(*args.add(1)).is_null()
        && CStr::from_ptr(*args.add(1)).to_bytes() == b"--getopenfilename";
    let mut cmd = match picker {
        Some(path) if file_open && path.is_file() && std::env::var_os("DISPLAY").is_some() =>
            std::process::Command::new(path),
        _ => std::process::Command::new("kdialog"),
    };
    let mut a = args.add(1);
    while !(*a).is_null() {
        cmd.arg(std::ffi::OsStr::from_bytes(CStr::from_ptr(*a).to_bytes()));
        a = a.add(1)
    }
    let Ok(v) = cmd.output() else { return -1 };
    if !v.status.success() || v.stdout.len() >= cap as usize {
        return -1;
    }
    v.stdout
        .as_ptr()
        .copy_to_nonoverlapping(out, v.stdout.len());
    v.stdout.len() as i32
}
pub(crate) unsafe fn newface(bytes: *const u8, len: i64) -> FT_Face {
    let mut lib = LIB.get();
    if lib.is_null() {
        if FT_Init_FreeType(&mut lib) != 0 {
            return null_mut();
        }
        LIB.set(lib)
    }
    let mut face = null_mut();
    if FT_New_Memory_Face(lib, bytes, len, 0, &mut face) != 0 {
        return null_mut();
    }
    face
}
pub(crate) unsafe fn finish_fonts() {
    let l = LIB.replace(null_mut());
    if !l.is_null() {
        FT_Done_FreeType(l);
    }
}
pub(crate) unsafe fn glyph(
    f: FT_Face,
    code: i32,
    name: *const i8,
    size: i32,
    m: *mut i32,
    data: *mut *const u8,
) -> i32 {
    if f.is_null() || FT_Set_Char_Size(f, 0, i64::from(size).abs(), 72, 72) != 0 {
        return 0;
    }
    let mut idx = if code < 0 {
        (!code) as u32
    } else if !name.is_null() {
        FT_Get_Name_Index(f, name.cast_mut())
    } else {
        0
    };
    if code >= 0 && idx == 0 {
        idx = FT_Get_Char_Index(f, code as _);
        if idx == 0 {
            let old = (*f).charmap;
            for i in 0..(*f).num_charmaps {
                FT_Set_Charmap(f, *(*f).charmaps.add(i as usize));
                idx = FT_Get_Char_Index(f, code as _);
                if idx != 0 {
                    break;
                }
            }
            if !old.is_null() {
                FT_Set_Charmap(f, old);
            }
        }
    }
    const NO_HINTING: i32 = 2;
    const NO_BITMAP: i32 = 8;
    const RENDER: i32 = 4;
    if FT_Load_Glyph(
        f,
        idx,
        NO_HINTING | NO_BITMAP | if size < 0 { 0 } else { RENDER },
    ) != 0
    {
        return 0;
    }
    let g = &*(*f).glyph;
    *m.add(5) = g.advance.x as _;
    if size >= 0 {
        let b = &g.bitmap;
        if b.pixel_mode != 2 || b.pitch < 0 {
            return 0;
        }
        [
            g.bitmap_left,
            g.bitmap_top,
            b.width as i32,
            b.rows as i32,
            b.pitch,
        ]
        .as_ptr()
        .copy_to_nonoverlapping(m, 5);
        *data = b.buffer;
    }
    1
}
pub(crate) unsafe fn start(n: i32) -> i32 {
    screen(|s| {
        let way = std::env::var("NITRO_WAYLAND")
            .map(|x| x != "0")
            .unwrap_or_else(|_| {
                std::env::var_os("DISPLAY").is_none()
                    && std::env::var_os("WAYLAND_DISPLAY").is_some()
            });
        if n < 1 {
            return 0;
        }
        if way {
            s.way = Way::open();
            if s.way.is_none() {
                return 0;
            }
        } else if !s.open() {
            return 0;
        }
        n
    })
}
pub(crate) unsafe fn finish() {
    screen(|s| {
        if let Some(w) = s.way.take() {
            w.close()
        } else if !s.d.is_null() {
            s.release();
            XCloseDisplay(s.d);
        }
        *s = Screen::default()
    })
}
pub(crate) unsafe fn mouse(y: *mut i32) -> i32 {
    screen(|s| {
        *y = s.y;
        s.x
    })
}
pub(crate) unsafe fn dropped() -> *const i8 {
    screen(|s| s.file.as_ref().map_or(null(), |v| v.as_ptr()))
}
pub(crate) unsafe fn watch_worker(fd: i32) {
    screen(|s| s.worker = (fd >= 0).then_some(fd))
}
pub(crate) unsafe fn pixels(w: i32, h: i32, b: *mut u32) -> *mut u32 {
    screen(|s| s.frame(w, h).unwrap_or(b))
}
pub(crate) unsafe fn cancel_frame() {
    screen(|s| s.release())
}
pub(crate) unsafe fn show(
    b: *const u32,
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    clear: i32,
    shift: i32,
    title: *const i8,
) {
    screen(|s| {
        let n = if shift == 0 {
            h
        } else {
            shift.saturating_abs()
        };
        if n <= 0 || n > h || w <= 0 {
            return;
        }
        let off = if shift > 0 { h - n } else { 0 };
        if let Some(a) = &s.way {
            a.show(b, w, h, x, y, clear, shift, n, off)
        } else {
            s.show(b, w, h, x, y, clear, shift, n, off)
        }
        if !title.is_null() {
            s.title(title)
        }
    })
}
pub(crate) unsafe fn caption(t: *const i8) {
    screen(|s| s.title(t))
}
pub(crate) unsafe fn ready(ms: i32) -> i32 {
    screen(|s| s.ready(ms))
}
// Wait at most once per idle interval, retaining any input for event().
pub(crate) unsafe fn idle_timeout() -> bool {
    screen(|s| {
        if s.way.is_some() {
            return s.ready(2000) == 0;
        }
        if XPending(s.d) != 0 {
            return false;
        }
        let mut fd = libc::pollfd {
            fd: XConnectionNumber(s.d),
            events: libc::POLLIN,
            revents: 0,
        };
        libc::poll(&mut fd, 1, 2000) == 0
    })
}
pub(crate) unsafe fn event(w: *mut i32, h: *mut i32) -> i32 {
    screen(|s| {
        if s.way.is_some() {
            s.way_event(w, h)
        } else {
            s.event(w, h)
        }
    })
}
pub(crate) unsafe fn repeat_input(k: i32, t: i32) -> i32 {
    screen(|s| s.repeat(k, t))
}
pub(crate) unsafe fn fullscreen() {
    screen(|s| s.full())
}
pub(crate) unsafe fn copy_text(v: *const i8) {
    screen(|s| s.copy(CStr::from_ptr(v)))
}
pub(crate) unsafe fn progress_bar(w: i32, h: i32, p: i32, n: i32) {
    screen(|s| {
        if s.way.is_none() && n > 0 {
            s.rect(0, h - 2, w, 2, 0x263445);
            s.rect(0, h - 2, (p as i64 * w as i64 / n as i64) as _, 2, 0x39bfa5);
            XFlush(s.d);
        }
    })
}
pub(crate) unsafe fn page_labels(w: i32, h: i32, start: i32, n: i32, cols: i32, rows: i32) {
    screen(|s| {
        for i in 0..(cols * rows).min(n - start) {
            let text = (start + i + 1).to_string();
            let x = i % cols * w / cols + 7;
            let y = i / cols * h / rows + 7;
            if let Some(a) = &mut s.way {
                a.label(x, y, 12 + text.len() as i32 * 8, &text)
            } else {
                s.rect(x, y, 12 + text.len() as i32 * 7, 19, 0x12323e);
                s.text(x + 6, y + 14, &text, 0xa7f3d0)
            }
        }
        s.flush()
    })
}
pub(crate) unsafe fn toolbar() {
    screen(|s| {
        if s.way.is_none() {
            s.rect(0, 0, 720, 28, 0x17354a)
        }
        for (i, t) in [
            "Abrir", "Buscar", "Voltar", "Avancar", "Zoom -", "Zoom +", "Ajustar", "Grade",
            "Notas", "Exportar",
        ]
        .iter()
        .enumerate()
        {
            let x = i as i32 * 72;
            if let Some(a) = &mut s.way {
                a.label(x, 0, 72, t)
            } else {
                s.text(x + 10, 18, t, 0xffffff)
            }
        }
        s.flush()
    })
}
