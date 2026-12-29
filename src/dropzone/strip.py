# A faixa na borda onde se largam ficheiros. Escreve na saída o que se fez ({"drop": caminhos} ou,
# levado até ao extremo do ecrã, {"carry": caminhos}) e sai.
# A extensão do GNOME põe-na no lugar; sem arrasto por cima, fecha-se sozinha.
import json
import os

import gi

gi.require_version('Gtk', '4.0')
gi.require_version('Gdk', '4.0')
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402

VERTICAL = os.environ['BINDNET_STRIP_SIDE'] in ('left', 'right')
# Sem nenhum arrasto a entrar (era a seleção de texto, por exemplo) sai depressa.
NEVER_ENTERED, LEFT, LONGEST = 1500, 1200, 60000


# As cores das janelas do Bindnet: fundo, texto, apagado, linha, realce e o seu fundo.
LIGHT = ('#ffffff', '#151922', '#626a79', '#e1e4ea', '#087e58', '#e6f4ee')
DARK = ('#151b28', '#f1f4f8', '#98a3b5', '#263041', '#1fbf86', '#14332a')
STYLE = '''
window.strip {{ background: transparent; box-shadow: none; }}
window.strip .card {{ background: {0}; color: {1}; border: 1px solid {3}; border-radius: 16px; margin: 10px; padding: 14px;
  box-shadow: 0 6px 18px rgba(0,0,0,0.22); transition: border-color 150ms, background-color 150ms; animation: enter 160ms ease-out; }}
window.strip .card.over {{ background: {5}; border-color: {4}; }}
window.strip .title {{ font-weight: 700; font-size: 15px; }} @keyframes enter {{ from {{ opacity: 0; }} to {{ opacity: 1; }} }}
window.strip .support {{ color: {2}; font-size: 12.5px; }}
window.strip image {{ color: {4}; }}
'''


def dark():
    forced = os.environ.get('BINDNET_STRIP_DARK')
    if forced:
        return forced == '1'
    return Gio.Settings.new('org.gnome.desktop.interface').get_string('color-scheme') == 'prefer-dark'


def card(window):
    sheet = Gtk.CssProvider()
    sheet.load_from_string(STYLE.format(*(DARK if dark() else LIGHT)))
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), sheet, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
    window.add_css_class('strip')
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
    box.add_css_class('card')
    icon = 'send-to-symbolic' if os.environ['BINDNET_STRIP_ACCEPTS'] == '1' else 'action-unavailable-symbolic'
    box.append(Gtk.Image(icon_name=icon, pixel_size=28))
    title, _, support = os.environ['BINDNET_STRIP'].partition('\n')
    for text, name in ((title, 'title'), (support, 'support')):
        label = Gtk.Label(label=text, wrap=True, justify=Gtk.Justification.CENTER, max_width_chars=18 if VERTICAL else 60)
        label.add_css_class(name)
        box.append(label)
    window.set_child(box)
    return box


def take(window, motion, app):
    # Só se querem os caminhos: nunca se aceita o largar, para a origem não copiar nem mover nada.
    target = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
    target.set_preload(True)
    paths = []

    def got(*_):
        value = target.get_value()
        if value is not None and not paths:
            paths.extend(path for path in (file.get_path() for file in value.get_files()) if path)
            if paths:
                print(json.dumps({'escape': []}), flush=True)

    def left(*_):  # O arrasto saiu daqui: está cancelado.
        if paths:
            print(json.dumps({'caught': paths}), flush=True)
            paths.clear()
            app.quit()

    target.connect('notify::value', got)
    target.connect('drop', lambda *_: False)
    motion.connect('leave', left)
    window.add_controller(target)


def run(app):
    window = Gtk.ApplicationWindow(application=app, title='Bindnet: largar ficheiros', decorated=False)
    window.set_default_size(220 if VERTICAL else 600, 600 if VERTICAL else 150)
    shown = card(window)
    # A apanhar não se vê nada: só lê o que o arrasto traz e sai.
    if os.environ.get('BINDNET_STRIP_TAKE') == '1':
        window.set_opacity(0.01)
    waiting = [0]

    def quit_in(milliseconds):
        if waiting[0]:
            GLib.source_remove(waiting[0])
        waiting[0] = GLib.timeout_add(milliseconds, app.quit) if milliseconds else 0

    motion = Gtk.DropControllerMotion()
    entered = [False]

    def enter(*_):
        entered[0] = True
        quit_in(0)

    motion.connect('enter', enter)
    motion.connect('enter', lambda *_: shown.add_css_class('over'))
    motion.connect('leave', lambda *_: (shown.remove_css_class('over'), quit_in(LEFT)))
    window.add_controller(motion)
    if os.environ.get('BINDNET_STRIP_TAKE') == '1':
        take(window, motion, app)
    elif os.environ['BINDNET_STRIP_ACCEPTS'] == '1':
        target = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
        target.set_preload(True)  # os caminhos logo à entrada, para o arrasto atravessar
        side, done = os.environ['BINDNET_STRIP_SIDE'], []

        def say(what, value):
            paths = [file.get_path() for file in value.get_files()]
            done.append(what)
            print(json.dumps({what: [path for path in paths if path]}), flush=True)
            app.quit()

        # A faixa abre com o ponteiro já encostado: o extremo só conta depois de ele ter estado
        # uns píxeis para dentro, senão atravessava logo e não se podia largar nela.
        armed = [False]

        def moved(_motion, x, y):
            from_edge = {'left': x, 'right': window.get_width() - 1 - x,
                         'top': y, 'bottom': window.get_height() - 1 - y}[side]
            armed[0] = armed[0] or from_edge >= 12
            value = target.get_value()
            if armed[0] and from_edge <= 2 and value is not None and not done:
                say('carry', value)

        if os.environ['BINDNET_STRIP_CARRIES'] == '1':
            motion.connect('motion', moved)

        def dropped(_target, value, _x, _y):
            if not done:
                say('drop', value)
            return True

        target.connect('drop', dropped)
        window.add_controller(target)
    app.connect('shutdown', lambda *_: entered[0] or print(json.dumps({'unused': []}), flush=True))
    quit_in(NEVER_ENTERED)
    GLib.timeout_add(LONGEST, app.quit)
    window.present()


application = Gtk.Application(flags=Gio.ApplicationFlags.NON_UNIQUE)
application.connect('activate', run)
application.run([])
