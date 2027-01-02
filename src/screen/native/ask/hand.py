# Carregar e largar num pedido. O que conta é o momento de carregar: quem carregou cedo demais não respondeu, mesmo que
# largue mais tarde.
SETTLES = .7  # s depois de mudar o que está à volta do clique, ou de outro clique
TAP = 1.0  # s: premida mais do que isto não é uma resposta; e a Esc, ao fim de três, sai da projeção
DOWN, HELD, UP = range(3)
THEIRS, OURS, LEAVES = range(3)


class Held:
    def __init__(self, key, id, since, counts):
        self.key, self.id, self.since, self.counts = key, id, since, counts


class Hand:
    # Quando a janela voltou a ter o foco: uma tecla ainda premida de antes parece acabada de premir, e não é resposta.
    returned = float('-inf')

    def ready(self, id, now):
        apart = self.acted is None or now - self.acted >= SETTLES
        return self.holds_keys() and apart and self.painted is not None and self.shot.id == id

    def quiet(self, point, now):
        """Está quieto o que interessa; se não, a pessoa fica a saber porque não contou."""
        self.moving = not self.still.since(point, now, SETTLES + self.slack)
        return not self.moving

    def answer(self, now, kind, *rest):
        self.acted, self.refused, self.moving = now, False, False
        return self.say(kind, *rest)

    def touch(self, id, point, now):
        """Carregou-se neste ponto da imagem."""
        self.touched = id if not self.local and self.ready(id, now) and self.quiet(point, now) else None

    def click(self, id, point, now):
        """E largou-se, no mesmo sítio."""
        touched, self.touched = self.touched, None
        if touched != id or touched is None or self.local or not self.ready(id, now):
            return None
        return self.answer(now, CLICK, struct.pack('>HH', *point))

    def holds_keys(self):
        """As três teclas são do pedido."""
        return self.shot is not None and not self.cramped and self.phase == ARMED

    def owned(self, key):
        """Foi premida num pedido: o resto dela também não é do outro computador, mesmo que o pedido já tenha saído."""
        return next((held for held in self.keys if held.key == key), None)

    def disown(self, key):
        self.keys = [held for held in self.keys if held.key != key]

    def let_go(self):
        """A janela perdeu o foco: o largar já não chega cá."""
        self.keys = []

    def typed(self, key, stroke, plain, seen, now):
        """De quem é a tecla, e o que há a responder. `seen`: o pedido está à vista; `plain`: sem Ctrl, Shift, Alt ou Super."""
        if stroke == DOWN:
            self.disown(key)
            if not (seen and self.holds_keys()):
                return THEIRS, None
            # Recusar nunca faz mal: a Esc não espera que a imagem assente.
            counts = plain and now - self.returned >= SETTLES and self.ready(self.shot.id, now) and (key == ESCAPE or not self.local and self.quiet(None, now))
            self.keys.append(Held(key, self.shot.id, now, counts))
            return OURS, None
        held = self.owned(key)
        if held is None:
            return THEIRS, None
        if stroke == HELD:
            return (LEAVES if key == ESCAPE and now - held.since >= 3 * TAP else OURS), None
        self.disown(key)
        taps = held.counts and plain and (key == ESCAPE or not self.local) and now - held.since < TAP and self.ready(held.id, now)
        return OURS, self.answer(now, PRESS, bytes([key])) if taps else None
