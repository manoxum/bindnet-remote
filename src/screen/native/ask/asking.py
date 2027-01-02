# O pedido na janela: o que chega do agente, da doca e do teclado, e o que se responde.
CODES = {28: ENTER, 96: ENTER, 1: ESCAPE, 15: TAB}  # como o evdev os conta; o 96 é o Enter dos números
MODS = Gdk.ModifierType.SHIFT_MASK | Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK
TROUBLED = IDENTITY, UNKNOWN


def clock():
    return GLib.get_monotonic_time() / 1e6


class Asking:
    arming = ticking = 0

    def build_ask(self):
        """Só com a chave que o agente deu a esta janela: um navegador com o mesmo endereço não a tem."""
        self.ask, self.sheet = Ask(), Sheet(self.ask_painted, self.ask_touched, self.ask_clicked)
        self.dock.add_sheet(self.sheet)
        if WINDOW_KEY:
            self.link.send(UAC_REPLY, b'\0' + WINDOW_KEY.encode())

    def ask_says(self, data):
        if data:
            self.link.send(UAC_REPLY, data)

    def on_ask(self, data):
        self.ask.take(data, clock())
        self.ask_shows()
        if self.ask.busy() and not self.ticking:
            self.ticking = GLib.timeout_add_seconds(1, self.ask_ticks)
        elif not self.ask.busy():
            self.arm_later(0)

    def ask_ticks(self):
        """O anel esvazia-se de segundo a segundo."""
        self.ask.expire(clock())
        self.ask_shows()
        if not self.ask.busy():
            self.ticking = 0
        return bool(self.ticking)

    def ask_shows(self):
        surface = self.window.get_surface()
        scale = surface.get_scale() if surface and hasattr(surface, 'get_scale') else self.window.get_scale_factor()
        screen = self.window.get_width(), self.window.get_height()
        by = 1
        if self.ask.shot:
            by = reduced(self.ask.shot.size, screen, scale)
            self.ask.fits(by >= LEGIBLE)
        if 'lost' in self.dock.scenes:
            return self.dock.tell('ask', None)
        found = told(self.ask, THERE, clock())
        if not found:
            return self.dock.tell('ask', None)
        title, note, tone, icon, part, acts, proof = found
        does = {ANSWERS: self.ask_answer, THERE_NOW: self.ask_leave, UNDERSTOOD: self.ask_understood, LINKS: self.ask_link}
        shown = self.ask.shot if proof else None
        self.sheet.show(shown, proof, by / scale, self.ask.phase == ARMED and not self.ask.local)
        self.dock.tell('ask', scene(title, note, icon, tone, part, acts=[(text, style, does.get(act), ready) for text, style, act, ready in acts],
                                    still=self.ask.trouble in TROUBLED, sheet=bool(shown)))

    def ask_covered(self):
        """A contagem da ligação caída tapa o pedido."""
        self.ask.hidden()
        self.arm_later(0)
        self.ask_shows()

    def arm_later(self, seconds=ARMS):
        if self.arming:
            GLib.source_remove(self.arming)
            self.arming = 0
        if seconds:
            self.arming = GLib.timeout_add(int(seconds * 1000), self.ask_armed)

    def ask_armed(self):
        self.arming = 0
        self.ask.armed()
        self.ask_shows()
        return False

    def ask_painted(self, id):
        if 'lost' not in self.dock.scenes and self.ask.paint(id, clock()):
            if self.ask.restarts():
                self.arm_later()
            self.ask_says(self.ask.shown())
            self.ask_shows()

    def ask_touched(self, id, point):
        self.ask.touch(id, point, clock())
        self.ask_shows()

    def ask_clicked(self, id, point):
        self.ask_says(self.ask.click(id, point, clock()))

    def ask_answer(self):
        # O que estivesse premido na projeção larga-se: não pode passar por uma resposta.
        self.input.release()
        said = self.ask.arm()
        if said:
            self.arm_later()
        self.ask_says(said)
        self.ask_shows()

    def ask_leave(self):
        """«Respondo lá»."""
        if self.ask.shot:
            self.ask_says(bytes([THERE_I_GO]))
        self.ask.reset()
        self.arm_later(0)
        self.ask_shows()

    def ask_understood(self):
        self.ask.understood()
        self.ask_shows()

    def ask_link(self):
        self.ask.understood()
        self.ask_shows()
        self.link_up()

    def ask_typed(self, code, stroke, state):
        """`True`: a tecla é do pedido e não segue para o outro computador."""
        key = CODES.get(code)
        if key is None:
            return False
        whose, said = self.ask.typed(key, stroke, not state & MODS, 'ask' in self.dock.scenes, clock())
        if whose == OURS:
            self.ask_says(said)
            self.ask_shows()
        elif whose == LEAVES:
            self.window.close()
        return whose != THEIRS
