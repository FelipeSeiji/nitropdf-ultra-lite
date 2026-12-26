// SPDX-License-Identifier: AGPL-3.0-or-later
#include <X11/Xlib.h>
#include <stdio.h>
#include <unistd.h>
#include <string.h>
#include <stdlib.h>
int main(int argc, char **argv)
{
    Display*d = XOpenDisplay(NULL);
    if (!d)
        return 2;
    Window r = DefaultRootWindow(d), a, b, *wins, w = 0;
    unsigned n;
    for (int i = 1; i < argc; i++) {
        if (*argv[i] == '@') {
            usleep(atoi(argv[i] + 1) * 1000);
            continue;
        }
        if (*argv[i] == '?') {
            for (int j = 0; j < 3000; j++) {
                XQueryTree(d, r, &a, &b, &wins, &n);
                w = 0;
                for (int k = 0; k < n; k++) {
                    char *s = 0;
                    if (XFetchName(d, wins[k], &s) && s) {
                        if (strstr(s, argv[i] + 1))
                            w = wins[k];
                        XFree(s);
                    }
                }
                XFree(wins);
                if (w)
                    break;
                usleep(1000);
            }
            if (!w)
                return 1;
            puts("ready");
            fflush(stdout);
            continue;
        }
        XEvent e = {0};
        e.xkey.display = d;
        e.xkey.window = w;
        e.xkey.root = r;
        e.xkey.same_screen = True;
        int x, y;
        if (sscanf(argv[i], "%d,%d", &x, &y) == 2) {
            e.type = ButtonPress;
            e.xbutton.x = x;
            e.xbutton.y = y;
            e.xbutton.button = 1;
            XSendEvent(d, w, False, ButtonPressMask, &e);
            if (x == 180)
                e.xbutton.x = 251;
            e.type = ButtonRelease;
            XSendEvent(d, w, False, ButtonReleaseMask, &e);
        } else {
            e.type = KeyPress;
            if (*argv[i] == '^') {
                e.xkey.state = ControlMask;
                argv[i]++;
            }
            e.xkey.keycode = XKeysymToKeycode(d, XStringToKeysym(argv[i]));
            XSendEvent(d, w, False, KeyPressMask, &e);
        }
        XFlush(d);
    }
    XSync(d, False);
}
