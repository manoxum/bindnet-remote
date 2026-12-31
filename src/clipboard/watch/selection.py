# Uma linha por cada vez que a área de transferência muda de dono (XFixes): não lê o conteúdo nem
# fica a perguntar. No GNOME com Wayland o sistema mantém a do XWayland igual, seja quem for que copie.
import ctypes, signal
from ctypes import byref, c_char_p, c_int, c_long, c_ulong, c_void_p

# Morre com o agente, mesmo que este acabe de repente.
ctypes.CDLL(None).prctl(1, signal.SIGKILL)
x11, fixes = ctypes.CDLL('libX11.so.6'), ctypes.CDLL('libXfixes.so.3')
x11.XOpenDisplay.restype, x11.XOpenDisplay.argtypes = c_void_p, [c_char_p]
x11.XDefaultRootWindow.restype, x11.XDefaultRootWindow.argtypes = c_ulong, [c_void_p]
x11.XInternAtom.restype, x11.XInternAtom.argtypes = c_ulong, [c_void_p, c_char_p, c_int]
x11.XNextEvent.argtypes = [c_void_p, c_void_p]
fixes.XFixesQueryExtension.argtypes = [c_void_p, c_void_p, c_void_p]
fixes.XFixesSelectSelectionInput.argtypes = [c_void_p, c_ulong, c_ulong, c_ulong]

display = x11.XOpenDisplay(None)
first, errors = c_int(), c_int()
if not display or not fixes.XFixesQueryExtension(display, byref(first), byref(errors)):
    raise SystemExit(3)
# 1: XFixesSetSelectionOwnerNotifyMask.
fixes.XFixesSelectSelectionInput(display, x11.XDefaultRootWindow(display), x11.XInternAtom(display, b'CLIPBOARD', 0), 1)
x11.XFlush.argtypes = [c_void_p]
x11.XFlush(display)
print('pronto', flush=True)
# Um XEvent tem 24 longs; começa pelo tipo.
event = (c_long * 24)()
while True:
    x11.XNextEvent(display, byref(event))
    if ctypes.cast(event, ctypes.POINTER(c_int))[0] == first.value:
        print('mudou', flush=True)
