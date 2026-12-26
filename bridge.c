// SPDX-License-Identifier: AGPL-3.0-or-later
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <stdio.h>
#include <stdlib.h>
#include <malloc.h>
#include <unistd.h>
#include <sys/wait.h>
#include <sys/ipc.h>
#include <sys/shm.h>
#include <X11/extensions/XShm.h>
#include <string.h>

int ask(char **args, char *out, int cap)
{
    int fd[2], status = 0, n = 0;
    if (pipe(fd))
        return -1;
    pid_t pid = fork();
    if (pid == 0) {
        close(fd[0]);
        dup2(fd[1], 1);
        close(fd[1]);
        execvp("kdialog", args);
        _exit(127);
    }
    close(fd[1]);
    while (n < cap) {
        int k = read(fd[0], out + n, cap - n);
        if (k <= 0)
            break;
        n += k;
    }
    close(fd[0]);
    if (pid < 0 || waitpid(pid, &status, 0) < 0 || status || n == cap)
        return -1;
    return n;
}
static int shm_ok, failed;
static XShmSegmentInfo seg;
static XImage *shared;
static int onerror(Display *display, XErrorEvent *err)
{
    failed = 1;
    return 0;
}

static Display *d;
static Window win;
static GC gc;
static Atom quit;
#include "desktop.h"
int start(int count)
{
    const char*way = getenv("NITRO_WAYLAND");
    if (way ? atoi(way) : (!getenv("DISPLAY") && getenv("WAYLAND_DISPLAY")))
        return way_start(count);
    mallopt(M_MMAP_THRESHOLD, 256 * 1024);
    if (count < 1 || !(d = XOpenDisplay(NULL)))
        return 0;
    shm_ok = !getenv("NITRO_NO_SHM") && XShmQueryExtension(d);
    int s = DefaultScreen(d);
    if (DefaultDepth(d, s) != 24 || DefaultVisual(d, s)->red_mask != 0xff0000)
        return 0;
    win = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 1000, 800, 0, 0, 0x20252c);
    unsigned long version = 5;
    XChangeProperty(d, win, atom("XdndAware"), XA_ATOM, 32, PropModeReplace, (unsigned char*)&version, 1);
    gc = DefaultGC(d, s);
    XSelectInput(d, win, ExposureMask | KeyPressMask | StructureNotifyMask | ButtonPressMask | ButtonReleaseMask | Button2MotionMask);
    quit = XInternAtom(d, "WM_DELETE_WINDOW", False);
    XSetWMProtocols(d, win, &quit, 1);
    XStoreName(d, win, "NitroPDF Ultra Lite");
    XClassHint h = {"nitropdf", "NitroPDF"};
    XSetClassHint(d, win, &h);
    XMapWindow(d, win);
    XEvent first;
    XWindowEvent(d, win, ExposureMask, &first);
    return count;
}
// Allocate transient shared images only for full frames. Small strips use XPutImage.
static void release_frame(void)
{
    if (!shared)
        return;
    XShmDetach(d, &seg);
    shared->data = NULL;
    XDestroyImage(shared);
    shared = NULL;
    shmdt(seg.shmaddr);
}
static unsigned char *frame(int w, int h, unsigned char *fallback)
{
    if (!shm_ok || h <= 128)
        return fallback;
    shared = XShmCreateImage(d, DefaultVisual(d, DefaultScreen(d)), 24, ZPixmap, NULL, &seg, w, h);
    if (!shared)
        goto fail;
    if (shared->bytes_per_line != 4 * w)
        goto fail;
    seg.shmid = shmget(IPC_PRIVATE, (size_t)w * h * 4, 0600 | IPC_CREAT);
    if (seg.shmid < 0)
        goto fail;
    seg.shmaddr = shmat(seg.shmid, NULL, 0);
    if (seg.shmaddr == (void*) -1) {
        shmctl(seg.shmid, IPC_RMID, NULL);
        goto fail;
    }
    shared->data = seg.shmaddr;
    seg.readOnly = True;
    XSync(d, False);
    failed = 0;
    XErrorHandler old = XSetErrorHandler(onerror);
    int ok = XShmAttach(d, &seg);
    XSync(d, False);
    XSetErrorHandler(old);
    shmctl(seg.shmid, IPC_RMID, NULL);
    if (ok && !failed)
        return (unsigned char*)seg.shmaddr;
    shmdt(seg.shmaddr);
fail:
    if (shared) {
        shared->data = NULL;
        XDestroyImage(shared);
        shared = NULL;
    }
    shm_ok = 0;
    return fallback;
}
unsigned char *pixels(int w, int h, unsigned char *fallback)
{
    return sw ? fallback : frame(w, h, fallback);
}
void show(char *buf, int w, int h, int left, int top, int clear, int shift, const char *title)
{
    if (sw) {
        way_show(buf, w, h, left, top, clear, shift, title);
        return;
    }
    int rows = shift ? abs(shift) : h;
    int offset = shift > 0 ? h - rows : 0;
    if (rows < h)
        XCopyArea(d, win, win, gc, left, top + (shift > 0 ? rows : 0), w, h - rows, left, top + (shift < 0 ? rows : 0));
    if (clear)
        XClearWindow(d, win);
    if (shared) {
        XShmPutImage(d, win, gc, shared, 0, 0, left, top + offset, w, rows, False);
        release_frame();
    } else {
        XImage *im = XCreateImage(d, DefaultVisual(d, DefaultScreen(d)), 24, ZPixmap, 0, buf, w, rows, 32, w * 4);
        if (!im)
            return;
        XPutImage(d, win, gc, im, 0, 0, left, top + offset, w, rows);
        im->data = NULL;
        XDestroyImage(im);
    }
    if (title)
        XStoreName(d, win, title);
    XFlush(d);
}
static Time last_time;
static int lx, ly;
static void serve(XSelectionRequestEvent *req);
int mouse(int *y)
{
    *y = my;
    return mx;
}
int event(int *w, int *h)
{
    if (sw)
        return way_event(w, h);
    XEvent e;
    for (;;) {
        XNextEvent(d, &e);
        switch (e.type) {
        case SelectionNotify:
            return xd_receive(&e.xselection);
        case ClientMessage:
            if (e.xclient.message_type == atom("WM_PROTOCOLS") && e.xclient.data.l[0] == quit)
                return 400002;
            if (e.xclient.message_type == atom("XdndPosition")) {
                sender = e.xclient.data.l[0];
                xd_reply("XdndStatus", 1);
            }
            if (e.xclient.message_type == atom("XdndDrop")) {
                sender = e.xclient.data.l[0];
                XConvertSelection(d, atom("XdndSelection"), atom("text/uri-list"), atom("NITRO_URI"), win, e.xclient.data.l[2]);
            }
            break;
        case ConfigureNotify:
            while (XCheckTypedWindowEvent(d, win, ConfigureNotify, &e)) {}
            *w = e.xconfigure.width;
            *h = e.xconfigure.height;
            return 1;
        case GraphicsExpose:
            if (!e.xgraphicsexpose.count)
                return 2;
            break;
        case Expose:
            if (!e.xexpose.count)
                return 2;
            break;
        case SelectionRequest:
            serve(&e.xselectionrequest);
            return 3;
        case MotionNotify:
            while (XCheckTypedWindowEvent(d, win, MotionNotify, &e)) {} mx = e.xmotion.x;
            my = e.xmotion.y;
            return 200003;
        case ButtonRelease:
            if (e.xbutton.button == 2)
                return 200002;
            mx = e.xbutton.x;
            my = e.xbutton.y;
            if (e.xbutton.button == 1) {
                int twice = e.xbutton.time && last_time && e.xbutton.time - last_time < 360 && abs(lx - mx) < 6 && abs(ly - my) < 6;
                last_time = twice ? 0 : e.xbutton.time;
                lx = mx;
                ly = my;
                return twice ? 200004 : 200001;
            }
            return 3;
        case ButtonPress:
            mx = e.xbutton.x;
            my = e.xbutton.y;
            return 100000 + e.xbutton.button + ((e.xbutton.state & ControlMask) ? 100 : 0);
        case KeyPress:
            if (e.xkey.state & ControlMask) {
                KeySym k = XLookupKeysym(&e.xkey, 0);
                if (k >= 'a' && k <= 'z')
                    return 300001 + k - 'a';
            }
            return XLookupKeysym(&e.xkey, (e.xkey.state & ShiftMask) ? 1 : 0);
        }
        if (!XPending(d))
            return 3;
    }
}
void finish(void)
{
    if (sw) {
        sd_Quit();
        return;
    }
    release_frame();
    XCloseDisplay(d);
}
static _Thread_local FT_Library ft;
FT_Face newface(const unsigned char *p, long len)
{
    FT_Face f = NULL;
    if (!ft && FT_Init_FreeType(&ft))
        return NULL;
    if (FT_New_Memory_Face(ft, p, len, 0, &f))
        return NULL;
    return f;
}
int glyph(FT_Face f, int code, const char *name, int size, int *metrics, unsigned char **data)
{
    int metrics_only = size < 0;
    if (metrics_only)
        size = -size;
    if (!f || FT_Set_Char_Size(f, 0, size, 72, 72))
        return 0;
    unsigned idx = code < 0 ? (unsigned)(-1 - code) : name ? FT_Get_Name_Index(f, (char*)name) : 0;
    if (code >= 0 && !idx)
        idx = FT_Get_Char_Index(f, code);
    if (code >= 0 && !idx && f->num_charmaps) {
        FT_CharMap m = f->charmap;
        for (int i = 0; i < f->num_charmaps && !idx; i++) {
            FT_Set_Charmap(f, f->charmaps[i]);
            idx = FT_Get_Char_Index(f, code);
        }
        if (m)
            FT_Set_Charmap(f, m);
    }
    if (FT_Load_Glyph(f, idx, (metrics_only ? 0 : FT_LOAD_RENDER) | FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP))
        return 0;
    FT_GlyphSlot g = f->glyph;
    if (metrics_only) {
        metrics[5] = g->advance.x;
        return 1;
    }
    if (g->bitmap.pixel_mode != FT_PIXEL_MODE_GRAY || g->bitmap.pitch < 0)
        return 0;
    metrics[0] = g->bitmap_left;
    metrics[1] = g->bitmap_top;
    metrics[2] = g->bitmap.width;
    metrics[3] = g->bitmap.rows;
    metrics[4] = g->bitmap.pitch;
    metrics[5] = g->advance.x;
    *data = g->bitmap.buffer;
    return 1;
}

// Consume only an adjacent identical event. Leave unrelated input in order.
#include <poll.h>
int repeat_input(int key, int timeout)
{
    if (sw) {
        return 0;
    }
    if (!XPending(d)) {
        struct pollfd fd = {ConnectionNumber(d), POLLIN, 0};
        if (poll(&fd, 1, timeout) <= 0 || !XPending(d))
            return 0;
    }
    XEvent e;
    XPeekEvent(d, &e);
    int code = -1;
    if (e.type == KeyPress)
        code = XLookupKeysym(&e.xkey, (e.xkey.state & ShiftMask) ? 1 : 0);
    if (e.type == ButtonPress)
        code = 100000 + e.xbutton.button + ((e.xbutton.state & ControlMask) ? 100 : 0);
    if (code != key)
        return 0;
    XNextEvent(d, &e);
    return 1;
}
#include <X11/Xatom.h>
static char *clip = NULL;
void copy_text(const char *s)
{
    if (sw) {
        sd_SetClipboardText(s);
        return;
    }
    free(clip);
    clip = strdup(s);
    XSetSelectionOwner(d, XInternAtom(d, "CLIPBOARD", False), win, CurrentTime);
    XFlush(d);
}
static void serve(XSelectionRequestEvent *req)
{
    XEvent e = {0};
    e.xselection = (XSelectionEvent) {
        .type = SelectionNotify, .display = d, .requestor = req->requestor,
        .selection = req->selection, .target = req->target, .time = req->time, .property = None
    };
    Atom utf = XInternAtom(d, "UTF8_STRING", False), targets = XInternAtom(d, "TARGETS", False);
    Atom p = req->property ? req->property : req->target;
    if (req->target == targets) {
        Atom list[] = {targets, utf};
        XChangeProperty(d, req->requestor, p, XA_ATOM, 32, PropModeReplace, (unsigned char*)list, 2);
        e.xselection.property = p;
    } else if (clip && req->target == utf) {
        size_t len = strlen(clip);
        for (size_t pos = 0; pos < len; pos += 200000)
            XChangeProperty(d, req->requestor, p, utf, 8, pos ? PropModeAppend : PropModeReplace, (unsigned char*)clip + pos, len - pos > 200000 ? 200000 : len - pos);
        e.xselection.property = p;
    }
    XSendEvent(d, req->requestor, False, 0, &e);
    XFlush(d);
}
void fullscreen(void)
{
    if (sw) {
        sd_SetWindowFullscreen(sw, (sd_GetWindowFlags(sw)&SDL_WINDOW_FULLSCREEN) ? 0 : SDL_WINDOW_FULLSCREEN_DESKTOP);
        return;
    }
    XEvent e = {0};
    e.xclient.type = ClientMessage;
    e.xclient.window = win;
    e.xclient.message_type = XInternAtom(d, "_NET_WM_STATE", False);
    e.xclient.format = 32;
    e.xclient.data.l[0] = 2;
    e.xclient.data.l[1] = XInternAtom(d, "_NET_WM_STATE_FULLSCREEN", False);
    XSendEvent(d, DefaultRootWindow(d), False, SubstructureRedirectMask | SubstructureNotifyMask, &e);
    XFlush(d);
}
void cancel_frame(void)
{
    release_frame();
}
static int wakefd = -1;
void watch_worker(int fd)
{
    wakefd = fd;
}
int ready(int ms)
{
    if (sw) {
        if (pending.type)
            return 1;
        if (sd_WaitEventTimeout(&pending, ms < 0 ? 10 : ms))
            return 1;
        pending.type = 0;
        return 0;
    }
    if (XPending(d))
        return 1;
    struct pollfd p[] = {{ConnectionNumber(d), POLLIN, 0}, {wakefd, POLLIN, 0}};
    if (poll(p, 2, wakefd < 0 ? 20 : ms) <= 0)
        return 0;
    if (p[1].revents) {
        unsigned long long v;
        read(wakefd, &v, 8);
        return 0;
    }
    return XPending(d);
}
void caption(const char* title)
{
    if (sw) {
        sd_SetWindowTitle(sw, title);
        return;
    }
    XStoreName(d, win, title);
    XFlush(d);
}
void progress_bar(int width, int height, int page, int count)
{
    if (sw) {
        return;
    }
    int x = (int)((long long)page * width / count);
    XSetForeground(d, gc, 0x263445);
    XFillRectangle(d, win, gc, 0, height - 2, width, 2);
    XSetForeground(d, gc, 0x39bfa5);
    XFillRectangle(d, win, gc, 0, height - 2, x, 2);
    XFlush(d);
}
void finish_fonts(void)
{
    if (ft) {
        FT_Done_FreeType(ft);
        ft = NULL;
    }
}
void page_labels(int width, int height, int start_page, int count, int cols, int rows)
{
    for (int i = 0; i < cols * rows && i + start_page < count; i++) {
        char label[24];
        int len = snprintf(label, sizeof(label), "%d", start_page + i + 1);
        int x = (i % cols) * width / cols + 7, y = (i / cols) * height / rows + 7;
        if (sw) {
            way_label(x, y, 12 + len * 8, label);
            continue;
        }
        XSetForeground(d, gc, 0x12323e);
        XFillRectangle(d, win, gc, x, y, 12 + len * 7, 19);
        XSetForeground(d, gc, 0xa7f3d0);
        XDrawString(d, win, gc, x + 6, y + 14, label, len);
    }
    if (sw)
        sd_UpdateWindowSurface(sw);
    else
        XFlush(d);
}

const char*dropped(void)
{
    return dropfile;
}
void toolbar(void)
{
    const char* labels[] = {"Abrir", "Buscar", "Voltar", "Avancar", "Zoom -", "Zoom +", "Ajustar", "Grade", "Notas", "Exportar"};
    if (sw) {
        for (int i = 0; i < 10; i++)
            way_label(i * 72, 0, 72, labels[i]);
        sd_UpdateWindowSurface(sw);
        return;
    }
    XSetForeground(d, gc, 0x17354a);
    XFillRectangle(d, win, gc, 0, 0, 720, 28);
    XSetForeground(d, gc, 0xffffff);
    for (int i = 0; i < 10; i++)
        XDrawString(d, win, gc, 10 + i * 72, 18, labels[i], strlen(labels[i]));
    XFlush(d);
}
#include "codecs.h"
