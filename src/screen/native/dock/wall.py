# O outro computador tem um UAC ou o bloqueio à frente e daqui não se vê: só se recusa, ou pede-se para passar a ver.
REFUSABLE = f'{THERE} pede autorização de administrador.'
UNSEEN = f'{THERE} pede uma autorização ou está bloqueado.'
# O ajudante não aceita nada nos primeiros instantes de um pedido.
READY, ANSWER = 1000, 3


class Wall:
    hiding = trying = 0
    refusable = walled = armed = linkable = False

    def wall_says(self, title='Responda no outro computador', note='', icon='system-lock-screen-symbolic', part=None, ready=None):
        if not self.walled:
            return self.dock.tell('wall', None)
        acts = [('Recusar', 'danger', self.refuse, self.armed if ready is None else ready)] if self.refusable else []
        acts += ([('Permitir daqui', '', self.link_up, True)] if self.linkable else []) + [self.quit]
        self.dock.tell('wall', scene(title, note or (REFUSABLE if self.refusable else UNSEEN), icon, part=part, acts=acts))

    def may_refuse(self, may):
        """O agente diz se há um pedido que daqui se pode recusar."""
        if may == self.refusable:
            return
        self.refusable, self.armed = may, False  # o pedido pode chegar antes de a parede estar à vista
        self.stop_trying()
        self.wall_says()
        if may:
            self.trying = GLib.timeout_add(READY, self.ready)

    def may_link(self, may):
        """Se daqui se pode pedir para ver e responder a estes pedidos."""
        self.ask.linkable = may
        if may != self.linkable:
            self.linkable = may
            self.wall_says()

    def link_up(self):
        """O resto faz-se no Bindnet dos dois computadores."""
        self.link.send(UAC_LINK)
        self.linkable = self.ask.linkable = False
        self.wall_says('Continue no Bindnet', f'Responda no {THERE} a este pedido e permita lá este computador. O código aparece no Bindnet daqui.')

    def stop_trying(self):
        if self.trying:
            GLib.source_remove(self.trying)
            self.trying = 0

    def ready(self, **words):
        self.trying, self.armed = 0, True
        self.wall_says(**words)
        return False

    def refuse(self):
        self.stop_trying()
        self.link.send(UAC_REFUSE)
        self.wall_says('A recusar…', f'À espera de que {THERE} feche o pedido.', '', 'spin', ready=False)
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
        self.bolt_locked(False)
        self.ask.nothing_there()
        self.ask_shows()
        self.asked = 0.0  # dois UAC seguidos: o segundo também conta
        self.again('fim do ecrã seguro')
        return False


