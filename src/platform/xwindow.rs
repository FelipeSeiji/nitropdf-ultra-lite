// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
static SHM_ERROR: AtomicBool = AtomicBool::new(false);
unsafe extern "C" fn failed(_: *mut Display, _: *mut XErrorEvent) -> i32 {
    SHM_ERROR.store(true, Ordering::Relaxed);
    0
}
impl Screen {
    unsafe fn atom(&self, v: &CStr) -> Atom {
        XInternAtom(self.d, v.as_ptr(), 0)
    }
    pub(super) unsafe fn open(&mut self) -> bool {
        libc::mallopt(-3, 256 * 1024);
        self.d = XOpenDisplay(null());
        let d = self.d;
        if d.is_null() {
            return false;
        }
        self.shm = std::env::var_os("NITRO_NO_SHM").is_none() && XShmQueryExtension(d) != 0;
        let s = XDefaultScreen(d);
        if XDefaultDepth(d, s) != 24 || (*XDefaultVisual(d, s)).red_mask != 0xff0000 {
            XCloseDisplay(d);
            self.d = null_mut();
            return false;
        }
        self.win = XCreateSimpleWindow(d, XDefaultRootWindow(d), 0, 0, 1000, 800, 0, 0, 0x20252c);
        let win = self.win;
        let ver = 5u64;
        XChangeProperty(
            d,
            win,
            self.atom(c"XdndAware"),
            XA_ATOM,
            32,
            PropModeReplace,
            (&ver as *const u64).cast(),
            1,
        );
        self.gc = XDefaultGC(d, s);
        XSelectInput(
            d,
            win,
            ExposureMask
                | KeyPressMask
                | StructureNotifyMask
                | ButtonPressMask
                | ButtonReleaseMask
                | Button2MotionMask,
        );
        self.quit = self.atom(c"WM_DELETE_WINDOW");
        XSetWMProtocols(d, win, &mut self.quit, 1);
        XStoreName(d, win, c"NitroPDF Ultra Lite".as_ptr());
        XSetClassHint(
            d,
            win,
            &mut XClassHint {
                res_name: c"nitropdf".as_ptr().cast_mut(),
                res_class: c"NitroPDF".as_ptr().cast_mut(),
            },
        );
        XMapWindow(d, win);
        let mut first = zeroed();
        XWindowEvent(d, win, ExposureMask, &mut first);
        true
    }
    unsafe fn discard(&mut self) {
        if !self.image.is_null() {
            (*self.image).data = null_mut();
            XDestroyImage(self.image);
            self.image = null_mut()
        }
    }
    pub(super) unsafe fn release(&mut self) {
        if let Some(mut seg) = self.segment.take() {
            XShmDetach(self.d, &mut *seg);
            self.discard();
            libc::shmdt(seg.shmaddr.cast());
        }
    }
    pub(super) unsafe fn frame(&mut self, w: i32, h: i32) -> Option<*mut u32> {
        if !self.shm || h <= 128 || w <= 0 {
            return None;
        }
        self.release();
        self.shm = false;
        let d = self.d;
        // XShm retains the segment address until the image is destroyed.
        let mut seg: Box<XShmSegmentInfo> = Box::new(zeroed());
        self.image = XShmCreateImage(
            d,
            XDefaultVisual(d, XDefaultScreen(d)),
            24,
            ZPixmap,
            null_mut(),
            &mut *seg,
            w as _,
            h as _,
        );
        if self.image.is_null() {
            return None;
        }
        if (*self.image).bytes_per_line != 4 * w {
            self.discard();
            return None;
        }
        seg.shmid = libc::shmget(
            libc::IPC_PRIVATE,
            w as usize * h as usize * 4,
            0o600 | libc::IPC_CREAT,
        );
        if seg.shmid < 0 {
            self.discard();
            return None;
        }
        seg.shmaddr = libc::shmat(seg.shmid, null(), 0).cast();
        if seg.shmaddr as isize == -1 {
            libc::shmctl(seg.shmid, libc::IPC_RMID, null_mut());
            self.discard();
            return None;
        }
        (*self.image).data = seg.shmaddr;
        seg.readOnly = 1;
        XSync(d, 0);
        SHM_ERROR.store(false, Ordering::Relaxed);
        let old = XSetErrorHandler(Some(failed));
        let ok = XShmAttach(d, &mut *seg);
        XSync(d, 0);
        XSetErrorHandler(old);
        libc::shmctl(seg.shmid, libc::IPC_RMID, null_mut());
        if ok == 0 || SHM_ERROR.load(Ordering::Relaxed) {
            libc::shmdt(seg.shmaddr.cast());
            self.discard();
            return None;
        }
        let data = seg.shmaddr.cast();
        self.segment = Some(seg);
        self.shm = true;
        Some(data)
    }
    pub(super) unsafe fn show(
        &mut self,
        b: *const u32,
        w: i32,
        h: i32,
        x: i32,
        y: i32,
        clear: i32,
        shift: i32,
        n: i32,
        off: i32,
    ) {
        let (d, win, g) = (self.d, self.win, self.gc);
        if n < h {
            XCopyArea(
                d,
                win,
                win,
                g,
                x,
                y + shift.max(0),
                w as _,
                (h - n) as _,
                x,
                y + (-shift).max(0),
            );
        }
        if clear != 0 {
            XClearWindow(d, win);
        }
        if self.segment.is_some() {
            XShmPutImage(d, win, g, self.image, 0, 0, x, y + off, w as _, n as _, 0);
            self.release()
        } else {
            let im = XCreateImage(
                d,
                XDefaultVisual(d, XDefaultScreen(d)),
                24,
                ZPixmap,
                0,
                b.cast_mut().cast(),
                w as _,
                n as _,
                32,
                w * 4,
            );
            if im.is_null() {
                return;
            }
            XPutImage(d, win, g, im, 0, 0, x, y + off, w as _, n as _);
            (*im).data = null_mut();
            XDestroyImage(im);
        }
        XFlush(d);
    }
    pub(super) unsafe fn title(&self, t: *const i8) {
        if let Some(a) = &self.way {
            a.api.SDL_SetWindowTitle(a.window, t)
        } else {
            XStoreName(self.d, self.win, t);
            XFlush(self.d);
        }
    }
    pub(super) unsafe fn flush(&self) {
        if let Some(a) = &self.way {
            a.api.SDL_UpdateWindowSurface(a.window);
        } else {
            XFlush(self.d);
        }
    }
    pub(super) unsafe fn rect(&self, x: i32, y: i32, w: i32, h: i32, c: u64) {
        XSetForeground(self.d, self.gc, c);
        XFillRectangle(self.d, self.win, self.gc, x, y, w as _, h as _);
    }
    pub(super) unsafe fn text(&self, x: i32, y: i32, t: &str, c: u64) {
        XSetForeground(self.d, self.gc, c);
        XDrawString(
            self.d,
            self.win,
            self.gc,
            x,
            y,
            t.as_ptr().cast(),
            t.len() as _,
        );
    }
    unsafe fn send(&self, target: Window, win: Window, mask: i64, name: &CStr, data: [i64; 5]) {
        let mut e: XEvent = zeroed();
        let m = &mut e.client_message;
        m.type_ = ClientMessage;
        m.window = win;
        m.format = 32;
        m.message_type = self.atom(name);
        m.data.as_longs_mut().copy_from_slice(&data);
        XSendEvent(self.d, target, 0, mask, &mut e);
        XFlush(self.d);
    }
    pub(super) unsafe fn full(&self) {
        if let Some(a) = &self.way {
            a.api.SDL_SetWindowFullscreen(
                a.window,
                if a.api.SDL_GetWindowFlags(a.window) & 1 != 0 {
                    0
                } else {
                    0x1001
                },
            );
            return;
        }
        self.send(
            XDefaultRootWindow(self.d),
            self.win,
            SubstructureRedirectMask | SubstructureNotifyMask,
            c"_NET_WM_STATE",
            [2, self.atom(c"_NET_WM_STATE_FULLSCREEN") as _, 0, 0, 0],
        )
    }
    pub(super) unsafe fn copy(&mut self, v: &CStr) {
        if let Some(a) = &self.way {
            a.api.SDL_SetClipboardText(v.as_ptr());
            return;
        }
        self.clip = Some(v.to_owned());
        XSetSelectionOwner(self.d, self.atom(c"CLIPBOARD"), self.win, CurrentTime);
        XFlush(self.d);
    }
    unsafe fn serve(&self, r: XSelectionRequestEvent) {
        let mut e: XEvent = zeroed();
        let s = &mut e.selection;
        s.type_ = SelectionNotify;
        s.display = self.d;
        s.requestor = r.requestor;
        s.selection = r.selection;
        s.target = r.target;
        s.time = r.time;
        let utf = self.atom(c"UTF8_STRING");
        let targets = self.atom(c"TARGETS");
        let p = if r.property == 0 {
            r.target
        } else {
            r.property
        };
        if r.target == targets {
            XChangeProperty(
                self.d,
                r.requestor,
                p,
                XA_ATOM,
                32,
                PropModeReplace,
                [targets, utf].as_ptr().cast(),
                2,
            );
            s.property = p;
        } else if r.target == utf {
            if let Some(v) = &self.clip {
                for (i, chunk) in v.as_bytes().chunks(200000).enumerate() {
                    XChangeProperty(
                        self.d,
                        r.requestor,
                        p,
                        utf,
                        8,
                        if i == 0 {
                            PropModeReplace
                        } else {
                            PropModeAppend
                        },
                        chunk.as_ptr(),
                        chunk.len() as _,
                    );
                }
                s.property = p;
            }
        }
        XSendEvent(self.d, r.requestor, 0, 0, &mut e);
        XFlush(self.d);
    }
    unsafe fn reply(&self, name: &CStr, ok: bool) {
        let copy = self.atom(c"XdndActionCopy") as i64;
        self.send(
            self.sender,
            self.sender,
            0,
            name,
            [self.win as _, ok as _, copy, 0, copy],
        )
    }
    unsafe fn receive(&mut self, e: XSelectionEvent) -> i32 {
        if e.selection != self.atom(c"XdndSelection") {
            return 3;
        }
        let (mut a, mut fmt, mut len, mut left, mut p) = (0, 0, 0, 0, null_mut());
        self.file = None;
        if e.property != 0
            && XGetWindowProperty(
                self.d, self.win, e.property, 0, 2048, 1, 0, &mut a, &mut fmt, &mut len, &mut left,
                &mut p,
            ) == 0
            && !p.is_null()
            && fmt == 8
            && left == 0
        {
            let uri = std::slice::from_raw_parts(p, len as usize)
                .split(|b| matches!(b, 0 | 10 | 13))
                .next()
                .unwrap_or_default();
            if uri.starts_with(b"file:///") {
                let mut path = Vec::new();
                let mut i = 7;
                while i < uri.len() {
                    if uri[i] == 37 && i + 2 < uri.len() {
                        if let (Some(a), Some(b)) = (
                            (uri[i + 1] as char).to_digit(16),
                            (uri[i + 2] as char).to_digit(16),
                        ) {
                            path.push((a * 16 + b) as u8);
                            i += 3;
                            continue;
                        }
                    }
                    path.push(uri[i]);
                    i += 1
                }
                if path.len() > 4 && path[path.len() - 4..].eq_ignore_ascii_case(b".pdf") {
                    self.file = CString::new(path).ok()
                }
            }
        }
        if !p.is_null() {
            XFree(p.cast());
        }
        self.reply(c"XdndFinished", self.file.is_some());
        if self.file.is_some() {
            400001
        } else {
            3
        }
    }
    pub(super) unsafe fn ready(&mut self, ms: i32) -> i32 {
        if let Some(a) = &mut self.way {
            if a.pending.type_ != 0
                || a.api
                    .SDL_WaitEventTimeout(&mut a.pending, if ms < 0 { 10 } else { ms })
                    != 0
            {
                return 1;
            }
            a.pending.type_ = 0;
            return 0;
        }
        if XPending(self.d) != 0 {
            return 1;
        }
        let fd = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let mut fds = [fd(XConnectionNumber(self.d)), fd(self.worker.unwrap_or(-1))];
        if libc::poll(
            fds.as_mut_ptr(),
            2,
            if self.worker.is_none() { 20 } else { ms },
        ) <= 0
        {
            return 0;
        }
        if fds[1].revents != 0 {
            let mut val = 0u64;
            libc::read(fds[1].fd, (&mut val as *mut u64).cast(), 8);
            return 0;
        }
        XPending(self.d)
    }
    unsafe fn input(e: &mut XEvent) -> i32 {
        if e.type_ == ButtonPress {
            return 100000
                + e.button.button as i32
                + if e.button.state & ControlMask != 0 {
                    100
                } else {
                    0
                };
        }
        if e.type_ != KeyPress {
            return -1;
        }
        if e.key.state & ControlMask != 0 {
            let k = XLookupKeysym(&mut e.key, 0) as i32;
            if (97..=122).contains(&k) {
                return 300001 + k - 97;
            }
        }
        let shift = (e.key.state & ShiftMask != 0) as i32;
        XLookupKeysym(&mut e.key, shift) as _
    }
    pub(super) unsafe fn repeat(&self, k: i32, timeout: i32) -> i32 {
        if self.way.is_some() {
            return 0;
        }
        let d = self.d;
        if XPending(d) == 0 {
            let mut p = libc::pollfd {
                fd: XConnectionNumber(d),
                events: libc::POLLIN,
                revents: 0,
            };
            if libc::poll(&mut p, 1, timeout) <= 0 || XPending(d) == 0 {
                return 0;
            }
        }
        let mut e = zeroed();
        XPeekEvent(d, &mut e);
        if Self::input(&mut e) != k {
            return 0;
        }
        XNextEvent(d, &mut e);
        1
    }
    #[allow(non_upper_case_globals)]
    pub(super) unsafe fn event(&mut self, w: *mut i32, h: *mut i32) -> i32 {
        let d = self.d;
        let mut e: XEvent = zeroed();
        loop {
            XNextEvent(d, &mut e);
            match e.type_ {
                SelectionNotify => return self.receive(e.selection),
                ClientMessage => {
                    let m = e.client_message;
                    let a = m.message_type;
                    if a == self.atom(c"WM_PROTOCOLS") && m.data.get_long(0) as u64 == self.quit {
                        return 400002;
                    }
                    if a == self.atom(c"XdndPosition") {
                        self.sender = m.data.get_long(0) as _;
                        self.reply(c"XdndStatus", true)
                    }
                    if a == self.atom(c"XdndDrop") {
                        self.sender = m.data.get_long(0) as _;
                        XConvertSelection(
                            d,
                            self.atom(c"XdndSelection"),
                            self.atom(c"text/uri-list"),
                            self.atom(c"NITRO_URI"),
                            self.win,
                            m.data.get_long(2) as _,
                        );
                    }
                }
                ConfigureNotify => {
                    // A resize invalidates the whole surface. Fold only consecutive
                    // damage notifications into it, preserving input order.
                    let mut dims = (e.configure.width, e.configure.height);
                    let limit = if crate::adaptive::pressure() != 0 {
                        512
                    } else {
                        192
                    };
                    for _ in 0..limit {
                        if XPending(d) == 0 {
                            break;
                        }
                        XPeekEvent(d, &mut e);
                        if !matches!(e.type_, ConfigureNotify | Expose) {
                            break;
                        }
                        XNextEvent(d, &mut e);
                        if e.type_ == ConfigureNotify {
                            dims = (e.configure.width, e.configure.height);
                        }
                    }
                    let changed = (*w, *h) != dims;
                    (*w, *h) = dims;
                    return if changed { 1 } else { 2 };
                }
                GraphicsExpose if e.graphics_expose.count == 0 => return 2,
                Expose if e.expose.count == 0 => return 2,
                SelectionRequest => {
                    self.serve(e.selection_request);
                    return 3;
                }
                MotionNotify => {
                    while XCheckTypedWindowEvent(d, self.win, MotionNotify, &mut e) != 0 {}
                    self.x = e.motion.x;
                    self.y = e.motion.y;
                    return 200003;
                }
                ButtonPress | ButtonRelease => {
                    let b = e.button;
                    self.x = b.x;
                    self.y = b.y;
                    if e.type_ == ButtonPress {
                        return Self::input(&mut e);
                    }
                    if b.button == 2 {
                        return 200002;
                    }
                    if b.button != 1 {
                        return 3;
                    }
                    let (time, x, y) = self.click;
                    let twice = time != 0
                        && b.time != 0
                        && b.time.wrapping_sub(time) < 360
                        && x.abs_diff(b.x) < 6
                        && y.abs_diff(b.y) < 6;
                    self.click = (if twice { 0 } else { b.time }, b.x, b.y);
                    return if twice { 200004 } else { 200001 };
                }
                KeyPress => return Self::input(&mut e),
                _ => {}
            }
            if XPending(d) == 0 {
                return 3;
            }
        }
    }
}
