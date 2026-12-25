#include <X11/Xlib.h>
#include <stdlib.h>
#include <stdio.h>
int main(int argc,char**argv){
 Display*d=XOpenDisplay(NULL);
 Window w=strtoul(argv[1],NULL,0);
 if(argc==2)XResizeWindow(d,w,1000,800);
 else{
 XKeyEvent k={.type=KeyPress,.display=d,.window=w,.root=DefaultRootWindow(d),.same_screen=True,.keycode=XKeysymToKeycode(d,XStringToKeysym(argv[2]))};
 int count=argc>3?atoi(argv[3]):1;for(int i=0;i<count;i++)XSendEvent(d,w,False,KeyPressMask,(XEvent*)&k);}
 XSync(d,0);XCloseDisplay(d);
}
