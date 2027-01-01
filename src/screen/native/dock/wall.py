# O outro computador tem um UAC ou o bloqueio à frente. Daqui só se recusa: aceitar é lá.
REFUSABLE = f'{THERE} pede autorização de administrador.'
UNSEEN = f'{THERE} pede uma autorização ou está bloqueado.'
# O ajudante não aceita nada nos primeiros instantes de um pedido.
READY, ANSWER = 1000, 3


class Wall:
    hiding = trying = 0
    refusable = walled = False

    def wall_says(self, title='Responda no outro computador', note='', icon='system-lock-screen-symbolic', part=None, ready=False):
        if not self.walled:
            return self.dock.tell('wall', None)
        acts = (('Recusar', 'danger', self.refuse, ready), self.quit) if self.refusable else (self.quit,)
        self.dock.tell('wall', scene(title, note or (REFUSABLE if self.refusable else UNSEEN), icon, part=part, acts=acts))

    def may_refuse(self, may):
        """O agente diz se há um pedido que daqui se pode recusar."""
        if may == self.refusable:
            return
        self.refusable = may
        self.stop_trying()
        self.wall_says()
        if may:
            self.trying = GLib.timeout_add(READY, self.ready)

    def stop_trying(self):
        if self.trying:
            GLib.source_remove(self.trying)
            self.trying = 0

    def ready(self, **words):
        self.trying = 0
        self.wall_says(ready=True, **words)
        return False

    def refuse(self):
        self.stop_trying()
        self.link.send(UAC_REFUSE)
        self.wall_says('A recusar…', f'À espera de que {THERE} feche o pedido.', '', 'spin')
        self.trying = GLib.timeout_add_seconds(ANSWER, self.kept)

    def kept(self):
        return self.ready(title='O pedido continua aberto', note=f'{THERE} não aceitou a recusa. Responda lá, ou autorize lá este computador.')

    def unseen(self, seconds):
        """Repete-o enquanto durar."""
        if self.hiding:
            GLib.source_remove(self.hiding)
            self.hiding = 0
        if seconds:
            self.hiding = GLib.timeout_add_seconds(seconds, self.seen_again)
            if not self.walled:
                self.walled = True
                self.wall_says()
        elif self.walled:
            self.seen_again()

    def seen_again(self):
        """A imagem que ficou é a do ecrã seguro até algo mudar lá: pede-se uma inteira."""
        self.hiding, self.walled = 0, False
        self.may_refuse(False)
        self.wall_says()
        self.asked = 0.0  # dois UAC seguidos: o segundo também conta
        self.again('fim do ecrã seguro')
        return False


