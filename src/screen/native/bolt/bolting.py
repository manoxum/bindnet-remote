# O desbloqueio na janela: o que chega do agente, do orbe e do teclado, e o que se responde.
class Bolting:
    unbolting = 0
    shifted, standing = 0, None  # quando mudou o cartão ou voltou o foco, e que cartão era

    def build_bolt(self):
        self.latch = Latch()
        self.face = Face(self.bolt_pressed, self.bolt_keyed)
        self.dock.add_face(self.face)
        # Carregar na imagem é voltar ao outro computador.
        back = Gtk.GestureClick(button=0)
        back.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        back.connect('pressed', lambda *_: self.bolt_left())
        self.picture.add_controller(back)

    def bolt_fine(self):
        """Num duplo clique em «Tentar de novo», o segundo apanhava o botão que apareceu no lugar dele."""
        if self.latch.phase != ENDED or clock() - self.shifted >= SETTLES:
            self.bolt_says(self.latch.leave())

    def bolt_left(self):
        """O clique que só traz a janela de volta, ou que apanha a doca a encolher debaixo do rato, não é desistir."""
        if self.latch.phase and clock() - self.shifted >= SETTLES:
            self.bolt_says(self.latch.leave())

    def bolt_says(self, data):
        if data:
            self.link.send(UNLOCK_ASK, data)
        # Os octetos que foram para a rede ficam com o Python: só se pode apagar o que é nosso.
        if isinstance(data, bytearray):
            data[:] = bytes(len(data))
        self.bolt_shows()

    def on_bolt(self, data):
        self.latch.take(data, clock())
        if self.latch.phase == ENDED and self.latch.how == OPENED:
            self.latch.reset()
            self.dock.tell('back', scene('Desbloqueado', 'A imagem voltou', 'object-select-symbolic', 'good', small=True), 2.6)
        self.bolt_shows()

    def bolt_locked(self, locked):
        self.bolt_says(self.latch.lock(locked))

    def bolt_pressed(self):
        if self.latch.phase == TYPING:
            return self.bolt_says(self.latch.send(clock()))
        # O que estivesse premido na projeção larga-se: daqui em diante as teclas são deste computador.
        self.input.release()
        self.bolt_says(self.latch.open(clock()))

    def bolt_keyed(self, digit):
        self.latch.rub(clock()) if digit is None else self.latch.put(digit, clock())
        self.bolt_shows()

    def bolt_typed(self, code, stroke, state):
        whose, said = self.latch.typed(code, stroke, not state & MODS, self.dock.top() == 'bolt', clock())
        if whose == LEAVES:
            self.window.close()
        elif whose == OURS:
            self.bolt_says(said)
        return whose != THEIRS

    def bolt_ticks(self):
        self.bolt_says(self.latch.waits(clock()))
        if self.latch.phase in (SHUT, ENDED):
            self.unbolting = 0
        return bool(self.unbolting)

    def bolt_shows(self):
        latch, found = self.latch, latched(self.latch, THERE)
        if self.standing != (latch.phase, latch.how):
            self.standing, self.shifted = (latch.phase, latch.how), clock()
        if not found:
            return self.dock.tell('bolt', None)
        title, about, tone, icon, acts = found
        does = {RETRY: self.bolt_pressed, FINE: self.bolt_fine}
        typing, shut = latch.phase == TYPING, latch.phase == SHUT
        acts = [self.quit[:3]] if shut else [(words, style, does[act]) for words, style, act in acts]
        ready = typing and len(latch.pin) >= SHORTEST
        self.face.show(title, about, tone, icon, acts, count=len(latch.pin) if typing else None, calls=shut or ready, pad=typing,
                       tap='Carregue no orbe para desbloquear' if shut else 'Enter ou o orbe para enviar' if ready else 'Escreva com o teclado' if typing else '',
                       safe=f'Confirmado · {latch.word} · vai cifrado e não se guarda' if typing else '',
                       spins=latch.phase in (CHECKING, SENDING), wrong=latch.how == WRONG)
        self.dock.tell('bolt', scene(title, still=True, face=True))
        if latch.phase in (CHECKING, TYPING, SENDING) and not self.unbolting:
            self.unbolting = GLib.timeout_add_seconds(1, self.bolt_ticks)
