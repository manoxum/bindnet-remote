# O ícone da janela na barra e no Alt+Tab. No GNOME em Wayland o ícone vem da entrada da aplicação
# com o mesmo identificador: cria-se uma, escondida, enquanto a janela existe, e apaga-se ao sair.
import atexit, hashlib


def show_icon(window, data):
    prefix = 'data:image/png;base64,'
    if not data.startswith(prefix):
        return False
    try:
        gi.require_version('GdkWayland', '4.0')
        from gi.repository import GdkWayland
        surface = window.get_surface()
        if not isinstance(surface, GdkWayland.WaylandToplevel):
            return False
        picture = base64.b64decode(data[len(prefix):])
        name = f'com.bindnet.Visor.x{hashlib.sha256(picture).hexdigest()[:16]}p{os.getpid()}'
        cache = os.path.join(GLib.get_user_runtime_dir(), 'bindnet')
        entries = os.path.join(GLib.get_user_data_dir(), 'applications')
        os.makedirs(cache, 0o700, exist_ok=True)
        os.makedirs(entries, exist_ok=True)
        image, entry = os.path.join(cache, name + '.png'), os.path.join(entries, name + '.desktop')
        with open(image, 'wb') as file:
            file.write(picture)
        with open(entry, 'w') as file:
            file.write(f'[Desktop Entry]\nType=Application\nName=Bindnet\nExec=true\nNoDisplay=true\nIcon={image}\nStartupWMClass={name}\n')
        for path in (image, entry):
            atexit.register(lambda path=path: os.path.exists(path) and os.remove(path))
        # O GNOME leva um instante a ver a entrada nova.
        GLib.timeout_add(1200, lambda: surface.set_application_id(name))
    except (ImportError, ValueError, OSError):
        pass
    return False
