# Rato, teclado e ficheiros largados na janela, ditos ao agente como a página os diz.
import http.client
from urllib.parse import quote

BUTTONS = {1: 272, 2: 274, 3: 273, 8: 275, 9: 276}
MOST, SIZE = 20, 128 << 20

class Input:
    def __init__(self, link, window, picture, say, escape, claims):
        self.claims, self.strokes = claims, set()
        self.link, self.picture, self.say, self.escape = link, picture, say, escape
        self.held, self.key, self.files, self.sending = set(), '', [], False
        self.window, self.projecting, self.inhibited = window, MODE == 'project', False
        motion = Gtk.EventControllerMotion()
        picture.add_controller(motion)
        motion.connect('motion', lambda _c, x, y: self.point(x, y))
        click = Gtk.GestureClick(button=0)
        click.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        click.connect('pressed', self.pressed)
        click.connect('released', lambda g, _n, _x, _y: self.press(BUTTON, BUTTONS.get(g.get_current_button()), False))
        click.connect('unpaired-release', lambda g, _x, _y, button, _s: self.press(BUTTON, BUTTONS.get(button), False))
        click.connect('cancel', lambda *_: self.release())
        picture.add_controller(click)
        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES)
        scroll.connect('scroll', self.scroll)
        picture.add_controller(scroll)
        keys = Gtk.EventControllerKey()
        keys.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        # O código do sistema é o do evdev mais 8, em Wayland e em X11.
        keys.connect('key-pressed', self.key_pressed)
        keys.connect('key-released', lambda _c, _v, code, state: self.key_released(code - 8, state))
        window.add_controller(keys)
        window.connect('notify::is-active', self.focused)
        drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
        drop.connect('drop', self.dropped)
        window.add_controller(drop)

    def area(self):
        """Onde a imagem está dentro do widget, sem as margens."""
        shown = self.picture.get_paintable()
        width, height = self.picture.get_width(), self.picture.get_height()
        wide, tall = shown.get_intrinsic_width(), shown.get_intrinsic_height()
        if not (wide and tall):
            return None
        scale = min(width / wide, height / tall)
        return (width - wide * scale) / 2, (height - tall * scale) / 2, wide * scale, tall * scale

    def point(self, x, y):
        area = self.area()
        if area:
            left, top, width, height = area
            at = lambda value: round(65535 * min(1, max(0, value)))
            self.link.send(POINTER, struct.pack('>HH', at((x - left) / width), at((y - top) / height)))

    def pressed(self, gesture, _count, x, y):
        self.point(x, y)
        code = BUTTONS.get(gesture.get_current_button())
        # Largado noutro computador, com o rato fora daqui, este largar nunca cá chegou.
        self.press(BUTTON, code, False)
        self.press(BUTTON, code, True)

    def press(self, kind, code, down):
        # Sem repetições, e só se larga o que foi premido aqui.
        if code is None or not 0 < code < 0x10000 or ((kind, code) in self.held) == down:
            return
        (self.held.add if down else self.held.discard)((kind, code))
        self.link.send(kind, struct.pack('>HB', code, down))
        if self.projecting and (kind, code) == (KEY, 1):
            self.escape(down)

    def release(self):
        if self.held:
            self.held.clear()
            self.link.send(LEAVE)
            self.escape(False)

    def scroll(self, controller, dx, dy):
        unit = 120 if controller.get_unit() == Gdk.ScrollUnit.WHEEL else 1.2
        self.link.send(SCROLL, struct.pack('>ii', round(dx * unit), round(dy * unit)))
        return True

    def shortcuts(self):
        """Na projeção, Print Screen, a tecla Super, Alt+Tab e os outros atalhos vão para a origem. O
        GNOME pergunta antes e Super+Esc devolve-os. Pede-se uma só vez: a pergunta tira o foco."""
        surface = self.window.get_surface()
        if self.projecting and not self.inhibited and surface is not None:
            self.inhibited = True
            surface.inhibit_system_shortcuts(None)

    def key_pressed(self, _controller, value, code, state):
        # Com os atalhos presos, Alt+F4 continua a fechar a janela daqui: é uma das saídas.
        if self.projecting and value == Gdk.KEY_F4 and state & Gdk.ModifierType.ALT_MASK:
            self.window.close()
            return True
        again = code - 8 in self.strokes
        self.strokes.add(code - 8)
        # A repetição não volta a premir o que «Responder» acabou de largar.
        if not self.claims(code - 8, HELD if again else DOWN, state) and not again:
            self.press(KEY, code - 8, True)
        return True

    def key_released(self, code, state):
        self.strokes.discard(code)
        if not self.claims(code, UP, state):
            self.press(KEY, code, False)

    def focused(self, window, _spec):
        if window.is_active():
            self.claims(None, DOWN, 0)
            self.shortcuts()
            self.link.send(CLIPBOARD)
        else:
            self.release()
            self.strokes.clear()
            self.claims(None, UP, 0)
            self.link.send(CLIPBOARD_REQUEST)

    def dropped(self, _target, value, _x, _y):
        files = [file.get_path() for file in value.get_files()]
        files = [path for path in files if path and os.path.isfile(path) and 0 < os.path.getsize(path) <= SIZE]
        if not (self.key and files) or len(self.files) + len(files) > MOST:
            self.say(f'Só ficheiros até 128 MB, {MOST} de cada vez.', 8)
            return False
        self.files += files
        if not self.sending:
            self.sending = True
            threading.Thread(target=self.upload, daemon=True).start()
        return True

    def upload(self):
        done, problems = 0, []
        while self.files:
            path = self.files.pop(0)
            name = os.path.basename(path)
            self.say(f'A enviar {name}…')
            try:
                server = http.client.HTTPConnection(ADDRESS.hostname, ADDRESS.port)
                with open(path, 'rb') as body:
                    headers = {'Origin': f'http://{ADDRESS.netloc}', 'X-Name': quote(name), 'Content-Length': str(os.path.getsize(path))}
                    server.request('POST', f'/drop/{self.key}', body, headers)
                    answer = server.getresponse()
                    if answer.status == 200:
                        done += 1
                    else:
                        problems.append(f'{name}: {answer.read().decode(errors="replace")}')
            except (OSError, http.client.HTTPException):
                problems.append(f'{name}: não foi possível enviar')
        self.sending = False
        sent = [f'Ficheiros entregues: {done}. Falta aceitar do outro lado.'] if done else []
        self.say(' '.join(sent + problems), 10)
