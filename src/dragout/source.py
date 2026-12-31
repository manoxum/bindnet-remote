# A origem do arrasto (fase 2): uma janela mínima debaixo do ponteiro. Diz "ready" quando o tem, e o
# botão injetado a seguir começa o arrasto dos ficheiros, só para copiar. Sai quando o arrasto acaba.
import ctypes
import json
import os

import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Gdk', '4.0')
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402


def pass_through(surface):
    """Região de entrada vazia, pelas bibliotecas C: sem o python3-gi-cairo o PyGObject não a
    consegue passar. O `hash` de um GObject é o seu ponteiro."""
    cairo, gtk = ctypes.CDLL('libcairo.so.2'), ctypes.CDLL('libgtk-4.so.1')
    cairo.cairo_region_create.restype = ctypes.c_void_p
    cairo.cairo_region_destroy.argtypes = [ctypes.c_void_p]
    gtk.gdk_surface_set_input_region.argtypes = [ctypes.c_void_p] * 2
    region = cairo.cairo_region_create()
    gtk.gdk_surface_set_input_region(hash(surface), region)
    cairo.cairo_region_destroy(region)


def run(app):
    window = Gtk.ApplicationWindow(application=app, title='Bindnet: arrastar', decorated=False, resizable=False)
    window.set_default_size(64, 64)
    window.set_child(Gtk.Image.new_from_icon_name('text-x-generic'))
    files = Gdk.FileList.new_from_list([Gio.File.new_for_path(path) for path in json.loads(os.environ['BINDNET_SOURCE'])])
    # Os ficheiros daqui podem ser movidos: na própria pasta não se faz nada, em vez de uma cópia.
    actions = Gdk.DragAction.COPY
    if os.environ.get('BINDNET_SOURCE_OWN') == '1':
        actions |= Gdk.DragAction.MOVE
    source = Gtk.DragSource(actions=actions)
    source.set_content(Gdk.ContentProvider.new_for_value(files))
    started, said = [False], [False]

    def began(_source, _drag):
        started[0] = True
        # A janela deixa de apanhar o ponteiro: quem recebe é o que está por baixo.
        pass_through(window.get_surface())
        window.set_opacity(0)

    source.connect('drag-begin', began)
    source.connect('drag-end', lambda *_: app.quit())
    source.connect('drag-cancel', lambda *_: app.quit() or False)
    window.add_controller(source)

    def entered(*_):
        if not said[0]:
            said[0] = True
            print('ready', flush=True)

    motion = Gtk.EventControllerMotion()
    motion.connect('enter', entered)
    window.add_controller(motion)
    GLib.timeout_add(5000, lambda: None if started[0] else app.quit())
    window.present()


application = Gtk.Application(flags=Gio.ApplicationFlags.NON_UNIQUE)
application.connect('activate', run)
application.run([])
