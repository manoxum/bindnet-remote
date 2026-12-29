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


def run(app):
    window = Gtk.ApplicationWindow(application=app, title='Bindnet: largar ficheiros', decorated=False)
    window.set_default_size(160 if VERTICAL else 600, 600 if VERTICAL else 72)
    label = Gtk.Label(label=os.environ['BINDNET_STRIP'], wrap=True, justify=Gtk.Justification.CENTER)
    label.set_max_width_chars(18 if VERTICAL else 80)
    window.set_child(label)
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
    motion.connect('leave', lambda *_: quit_in(LEFT))
    window.add_controller(motion)
    if os.environ['BINDNET_STRIP_ACCEPTS'] == '1':
        target = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
        # Os caminhos lêem-se logo à entrada, para o arrasto poder atravessar.
        target.set_preload(True)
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
    # Nenhum arrasto chegou a entrar: o agente fica um tempo sem voltar a abrir a faixa.
    app.connect('shutdown', lambda *_: entered[0] or print(json.dumps({'unused': []}), flush=True))
    quit_in(NEVER_ENTERED)
    GLib.timeout_add(LONGEST, app.quit)
    window.present()


application = Gtk.Application(flags=Gio.ApplicationFlags.NON_UNIQUE)
application.connect('activate', run)
application.run([])
