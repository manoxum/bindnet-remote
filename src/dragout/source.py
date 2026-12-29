# A origem do arrasto (fase 2): uma janela mínima debaixo do ponteiro. Diz "ready" quando o tem, e o
# botão injetado a seguir começa o arrasto dos ficheiros, só para copiar. Sai quando o arrasto acaba.
import json
import os

import cairo
import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Gdk', '4.0')
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402


def run(app):
    window = Gtk.ApplicationWindow(application=app, title='Bindnet: arrastar', decorated=False, resizable=False)
    window.set_default_size(64, 64)
    window.set_child(Gtk.Image.new_from_icon_name('text-x-generic'))
    files = Gdk.FileList.new_from_list([Gio.File.new_for_path(path) for path in json.loads(os.environ['BINDNET_SOURCE'])])
    source = Gtk.DragSource(actions=Gdk.DragAction.COPY)
    source.set_content(Gdk.ContentProvider.new_for_value(files))
    started, said = [False], [False]

    def began(_source, _drag):
        started[0] = True
        # A janela deixa de apanhar o ponteiro: quem recebe é o que está por baixo.
        window.get_surface().set_input_region(cairo.Region())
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
