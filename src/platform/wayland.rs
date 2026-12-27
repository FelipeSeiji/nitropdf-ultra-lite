// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
impl Way {
    pub(super) unsafe fn open() -> Option<Self> {
        let api = Sdl::new("libSDL2-2.0.so.0").ok()?;
        std::env::set_var("SDL_VIDEODRIVER", "wayland");
        if api.SDL_Init(0x20) != 0 {
            return None;
        }
        let window =
            api.SDL_CreateWindow(c"NitroPDF".as_ptr(), 0x1fff0000, 0x1fff0000, 1000, 800, 32);
        if window.is_null() {
            api.SDL_Quit();
            return None;
        }
        Some(Self {
            api,
            window,
            pending: zeroed(),
            face: null_mut(),
            library: null_mut(),
        })
    }
    pub(super) unsafe fn close(self) {
        if !self.face.is_null() {
            FT_Done_Face(self.face);
        }
        if !self.library.is_null() {
            FT_Done_FreeType(self.library);
        }
        self.api.SDL_Quit()
    }
    unsafe fn surface(&self, x: i32, y: i32, w: i32, h: i32) -> Option<(*mut u32, usize, usize)> {
        let s = self.api.SDL_GetWindowSurface(self.window).as_ref()?;
        if (*s.format).BytesPerPixel != 4
            || x < 0
            || y < 0
            || w > s.w - x
            || h > s.h - y
            || s.pixels.is_null()
            || s.pitch < 4 * s.w
            || s.pitch % 4 != 0
        {
            return None;
        }
        Some((s.pixels.cast(), s.pitch as usize / 4, s.h as usize))
    }
    pub(super) unsafe fn show(
        &self,
        buf: *const u32,
        w: i32,
        h: i32,
        x: i32,
        y: i32,
        clear: i32,
        shift: i32,
        n: i32,
        offset: i32,
    ) {
        let Some((p, stride, height)) = self.surface(x, y, w, h) else {
            return;
        };
        if clear != 0 {
            p.write_bytes(0x26, height * stride)
        }
        let row = |i: i32| p.add((y + i) as usize * stride + x as usize);
        if shift > 0 {
            for i in 0..h - n {
                row(i + n).copy_to(row(i), w as _)
            }
        } else if shift < 0 {
            for i in (n..h).rev() {
                row(i - n).copy_to(row(i), w as _)
            }
        }
        for i in 0..n {
            buf.add(i as usize * w as usize)
                .copy_to_nonoverlapping(row(i + offset), w as _)
        }
        self.api.SDL_UpdateWindowSurface(self.window);
    }
    pub(super) unsafe fn label(&mut self, x: i32, y: i32, w: i32, text: &str) {
        let Some((base, stride, _)) = self.surface(x, y, w, 26) else {
            return;
        };
        let pixel = |i: i32, j: i32| base.add(j as usize * stride + i as usize);
        for j in y..y + 26 {
            for i in x..x + w {
                *pixel(i, j) = 0xff17354a
            }
        }
        if self.library.is_null() && FT_Init_FreeType(&mut self.library) != 0 {
            return;
        }
        if self.face.is_null()
            && FT_New_Face(
                self.library,
                c"/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".as_ptr(),
                0,
                &mut self.face,
            ) != 0
        {
            return;
        }
        FT_Set_Pixel_Sizes(self.face, 0, 12);
        let mut pen = x + 5;
        for ch in text.bytes() {
            if FT_Load_Char(self.face, ch as _, 4) != 0 {
                continue;
            }
            let g = &*(*self.face).glyph;
            let b = &g.bitmap;
            if b.pixel_mode == 2 && b.pitch >= 0 {
                for j in 0..b.rows as i32 {
                    for i in 0..b.width as i32 {
                        let xx = pen + g.bitmap_left + i;
                        let yy = y + 17 - g.bitmap_top + j;
                        if (x..x + w).contains(&xx)
                            && (y..y + 26).contains(&yy)
                            && *b.buffer.add((j * b.pitch + i) as usize) > 85
                        {
                            *pixel(xx, yy) = 0xffffffff
                        }
                    }
                }
            }
            pen += (g.advance.x >> 6) as i32
        }
    }
}
impl Screen {
    pub(super) unsafe fn way_event(&mut self, w: *mut i32, h: *mut i32) -> i32 {
        let a = self.way.as_mut().unwrap();
        let mut e = std::mem::replace(&mut a.pending, zeroed());
        if e.type_ == 0 && a.api.SDL_WaitEventTimeout(&mut e, -1) == 0 {
            return 3;
        }
        match e.type_ {
            0x100 => 400002,
            0x1000 => {
                let p = e.drop.file;
                if p.is_null() {
                    return 3;
                }
                self.file = Some(CStr::from_ptr(p).to_owned());
                a.api.SDL_free(p.cast());
                400001
            }
            0x200 => match e.window.event {
                14 => 400002,
                6 => {
                    *w = e.window.data1;
                    *h = e.window.data2;
                    1
                }
                3 => 2,
                _ => 3,
            },
            0x403 => {
                let base = if e.wheel.y > 0 { 100004 } else { 100005 };
                base + if a.api.SDL_GetModState() & 192 != 0 {
                    100
                } else {
                    0
                }
            }
            0x400 => {
                self.x = e.motion.x;
                self.y = e.motion.y;
                if e.motion.state & 2 != 0 {
                    200003
                } else {
                    3
                }
            }
            0x401 | 0x402 => {
                self.x = e.button.x;
                self.y = e.button.y;
                if e.type_ == 0x401 {
                    return 100000 + e.button.button as i32;
                }
                match e.button.button {
                    1 if e.button.clicks == 2 => 200004,
                    1 => 200001,
                    2 => 200002,
                    _ => 3,
                }
            }
            0x300 => {
                let k = e.key.keysym.sym;
                let m = e.key.keysym.mod_;
                match k {
                    97..=122 if m & 192 != 0 => 300001 + k - 97,
                    97..=122 if m & 3 != 0 => k - 32,
                    27 => 65307,
                    13 => 65293,
                    8 => 65288,
                    _ if k & 0x40000000 != 0 => match k & 0xffff {
                        58..=69 => 65470 + (k & 0xffff) - 58,
                        74 => 65360,
                        77 => 65367,
                        80 => 65361,
                        82 => 65362,
                        79 => 65363,
                        81 => 65364,
                        75 => 65365,
                        78 => 65366,
                        _ => k,
                    },
                    _ => k,
                }
            }
            _ => 3,
        }
    }
}
