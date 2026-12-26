// SPDX-License-Identifier: AGPL-3.0-or-later
#include <SDL2/SDL.h>
#include <dlfcn.h>
#include <X11/Xatom.h>
#include <ctype.h>
static int mx, my;
static char dropfile[8192];
static SDL_Window*sw;
static SDL_Event pending;
#define SDL_API(X) X(Init) X(CreateWindow) X(GetWindowSurface) X(UpdateWindowSurface) X(WaitEventTimeout) X(SetWindowTitle) X(SetWindowFullscreen) X(GetWindowFlags) X(SetClipboardText) X(Quit) X(free) X(GetModState) X(SetHint) X(GetError)
#define DECL(f) static __typeof__(&SDL_##f) sd_##f;
SDL_API(DECL)
static int way_start(int count)
{
    void*lib = dlopen("libSDL2-2.0.so.0", RTLD_NOW | RTLD_LOCAL);
    if (!lib)
        return 0;
#define LOAD(f) if(!(sd_##f=dlsym(lib,"SDL_"#f)))return 0;
    SDL_API(LOAD)
    setenv("SDL_VIDEODRIVER", "wayland", 1);
    if (sd_Init(SDL_INIT_VIDEO))
        return 0;
    sw = sd_CreateWindow("NitroPDF", SDL_WINDOWPOS_UNDEFINED, SDL_WINDOWPOS_UNDEFINED, 1000, 800, SDL_WINDOW_RESIZABLE);
    return sw ? count : 0;
}
static void way_show(char*buf, int w, int h, int x, int y, int clear, int shift, const char*title)
{
    SDL_Surface*s = sd_GetWindowSurface(sw);
    if (!s) {
        fprintf(stderr, "SDL %s\n", sd_GetError());
        return;
    }
    if (s->format->BytesPerPixel != 4 || x < 0 || y < 0 || x + w > s->w || y + h > s->h)
        return;
    if (clear)
        memset(s->pixels, 0x26, s->h * s->pitch);
    int n = shift ? abs(shift) : h;
    unsigned char*base = (unsigned char*)s->pixels + y * s->pitch + 4 * x;
    if (shift > 0)
        for (int i = 0; i < h - n; i++)
            memmove(base + i * s->pitch, base + (i + n)*s->pitch, 4 * w);
    if (shift < 0)
        for (int i = h - 1; i >= n; i--)
            memmove(base + i * s->pitch, base + (i - n)*s->pitch, 4 * w);
    for (int i = 0; i < n; i++)
        memcpy(base + (i + (shift > 0 ? h - n : 0))*s->pitch, buf + i * w * 4, 4 * w);
    if (title)
        sd_SetWindowTitle(sw, title);
    sd_UpdateWindowSurface(sw);
}
static int way_event(int*w, int*h)
{
    SDL_Event e = pending;
    pending.type = 0;
    if (!e.type && !sd_WaitEventTimeout(&e, -1))
        return 3;
    switch (e.type) {
    case SDL_QUIT:
        return 400002;
    case SDL_DROPFILE:
        snprintf(dropfile, sizeof(dropfile), "%s", e.drop.file);
        sd_free(e.drop.file);
        return 400001;
    case SDL_WINDOWEVENT:
        if (e.window.event == SDL_WINDOWEVENT_CLOSE)
            return 400002;
        if (e.window.event == SDL_WINDOWEVENT_SIZE_CHANGED) {
            *w = e.window.data1;
            *h = e.window.data2;
            return 1;
        }
        return e.window.event == SDL_WINDOWEVENT_EXPOSED ? 2 : 3;
    case SDL_MOUSEWHEEL:
        return (e.wheel.y > 0 ? 100004 : 100005) + ((sd_GetModState()&KMOD_CTRL) ? 100 : 0);
    case SDL_MOUSEMOTION:
        mx = e.motion.x;
        my = e.motion.y;
        return (e.motion.state & SDL_BUTTON_MMASK) ? 200003 : 3;
    case SDL_MOUSEBUTTONDOWN:
    case SDL_MOUSEBUTTONUP:
        mx = e.button.x;
        my = e.button.y;
        if (e.type == SDL_MOUSEBUTTONDOWN)
            return 100000 + e.button.button;
        return e.button.button == 1 ? (e.button.clicks == 2 ? 200004 : 200001) : e.button.button == 2 ? 200002 : 3;
    case SDL_KEYDOWN: {
        int k = e.key.keysym.sym, m = e.key.keysym.mod;
        if (k >= 'a' && k <= 'z')
            return (m & KMOD_CTRL) ? 300001 + k - 'a' : (m & KMOD_SHIFT) ? k - 32 : k;
        if (k >= SDLK_F1 && k <= SDLK_F12)
            return 65470 + k - SDLK_F1;
        switch (k) {
        case SDLK_ESCAPE:
            return 65307;
        case SDLK_RETURN:
            return 65293;
        case SDLK_BACKSPACE:
            return 65288;
        case SDLK_HOME:
            return 65360;
        case SDLK_END:
            return 65367;
        case SDLK_LEFT:
            return 65361;
        case SDLK_UP:
            return 65362;
        case SDLK_RIGHT:
            return 65363;
        case SDLK_DOWN:
            return 65364;
        case SDLK_PAGEUP:
            return 65365;
        case SDLK_PAGEDOWN:
            return 65366;
        default:
            return k;
        }
    }
    }
    return 3;
}
static Window sender;
static Atom atom(const char*name)
{
    return XInternAtom(d, name, False);
}
static void xd_reply(const char*name, int ok)
{
    XEvent e = {0};
    e.xclient.type = ClientMessage;
    e.xclient.window = sender;
    e.xclient.format = 32;
    e.xclient.message_type = atom(name);
    e.xclient.data.l[0] = win;
    e.xclient.data.l[1] = ok;
    e.xclient.data.l[2] = e.xclient.data.l[4] = atom("XdndActionCopy");
    XSendEvent(d, sender, False, NoEventMask, &e);
    XFlush(d);
}
static int xd_receive(XSelectionEvent*e)
{
    if (e->selection != atom("XdndSelection"))
        return 3;
    Atom a;
    int fmt;
    unsigned long len, left;
    unsigned char*p = NULL;
    int ok = 0;
    if (e->property && XGetWindowProperty(d, win, e->property, 0, 2048, True, AnyPropertyType, &a, &fmt, &len, &left, &p) == Success && p && fmt == 8 && !left && len > 7 && !memcmp(p, "file:///", 8)) {
        size_t j = 0;
        for (size_t i = 7; i < len && p[i] && p[i] != '\r' && p[i] != '\n' && j < sizeof(dropfile) - 1; i++) {
            if (p[i] == '%' && i + 2 < len && isxdigit(p[i + 1]) && isxdigit(p[i + 2])) {
                char hex[] = {p[i + 1], p[i + 2], 0};
                dropfile[j++] = strtol(hex, NULL, 16);
                i += 2;
            } else
                dropfile[j++] = p[i];
        }
        dropfile[j] = 0;
        ok = j > 4 && !strcasecmp(dropfile + j - 4, ".pdf") && strlen(dropfile) == j;
    }
    if (p)
        XFree(p);
    xd_reply("XdndFinished", ok);
    return ok ? 400001 : 3;
}
static void way_label(int x, int y, int width, const char*text)
{
    SDL_Surface*s = sd_GetWindowSurface(sw);
    if (!s || s->format->BytesPerPixel != 4 || x < 0 || y < 0 || x + width > s->w || y + 26 > s->h)
        return;
    unsigned int*base = (unsigned int*)s->pixels;
    int stride = s->pitch / 4;
    for (int j = 0; j < 26; j++)
        for (int i = 0; i < width; i++)
            base[(y + j)*stride + x + i] = 0xff17354a;
    static FT_Library library;
    static FT_Face face;
    if (!library && FT_Init_FreeType(&library))
        return;
    if (!face && FT_New_Face(library, "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0, &face))
        return;
    FT_Set_Pixel_Sizes(face, 0, 12);
    int pen = x + 5;
    for (; *text; text++)
        if (!FT_Load_Char(face, *text, FT_LOAD_RENDER)) {
            FT_GlyphSlot g = face->glyph;
            for (int j = 0; j < g->bitmap.rows; j++)
                for (int i = 0; i < g->bitmap.width; i++) {
                    int xx = pen + g->bitmap_left + i, yy = y + 17 - g->bitmap_top + j;
                    if (xx >= 0 && xx < s->w && yy >= 0 && yy < s->h && g->bitmap.buffer[j * g->bitmap.pitch + i] > 85)
                        base[yy * stride + xx] = 0xffffffff;
                }
            pen += g->advance.x >> 6;
        }
}
