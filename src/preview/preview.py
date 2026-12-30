# Escreve na saída a miniatura de um ficheiro, ou um ícone: largura, altura (u16) e os píxeis RGBA.
# Sem nada que se possa mostrar, não escreve nada.
import hashlib
import os
import pathlib
import struct
import sys

import gi

gi.require_version('GdkPixbuf', '2.0')
from gi.repository import GdkPixbuf, Gio, GLib  # noqa: E402

MAX = 96
# Uma imagem maior que isto não se abre só para a miniatura.
HEAVY = 40 << 20


def of_file(path):
    name = hashlib.md5(pathlib.Path(os.path.abspath(path)).as_uri().encode()).hexdigest()
    cache = os.path.join(GLib.get_user_cache_dir(), 'thumbnails')
    for size in ('normal', 'large'):
        ready = os.path.join(cache, size, name + '.png')
        if os.path.isfile(ready) and os.path.getmtime(ready) >= os.path.getmtime(path):
            return ready
    kind = Gio.content_type_guess(os.path.basename(path), None)[0]
    if kind.startswith('image/') and os.path.isfile(path) and os.path.getsize(path) <= HEAVY:
        return path
    return None


def of_icon(text):
    gi.require_version('Gtk', '4.0')
    gi.require_version('Gdk', '4.0')
    from gi.repository import Gdk, Gtk
    Gtk.init()
    theme = Gtk.IconTheme.get_for_display(Gdk.Display.get_default())
    found = theme.lookup_by_gicon(Gio.Icon.new_for_string(text), 64, 1, Gtk.TextDirection.NONE, 0)
    return found.get_file().get_path() if found and found.get_file() else None


def main():
    what, value = sys.argv[1], sys.argv[2]
    path = of_file(value) if what == 'file' else of_icon(value)
    if not path:
        return
    side = MAX if what == 'file' else 48
    image = GdkPixbuf.Pixbuf.new_from_file_at_size(path, side, side).apply_embedded_orientation()
    image = image.add_alpha(False, 0, 0, 0) if not image.get_has_alpha() else image
    width, height, stride = image.get_width(), image.get_height(), image.get_rowstride()
    pixels = image.get_pixels()
    rows = b''.join(pixels[row * stride:row * stride + width * 4] for row in range(height))
    sys.stdout.buffer.write(struct.pack('>HH', width, height) + rows)


main()
