# Desbloquear o outro computador com o PIN escrito aqui: em que ponto vai, e de quem é cada tecla. O PIN nunca se mostra, não se
# cola nem se guarda; apaga-se ao enviar, ao cancelar e ao fim de um minuto sem se escrever.
MAY, CONFIRMED, OPENED, WRONG, UNTRIED, UNSURE, SPENT, UNLINKED, SILENT, FAR, CHANGED = range(11)  # como em wire/bolt.rs
DROPS, OPENS, TYPED = range(3)
SHUT, CHECKING, TYPING, SENDING, ENDED = range(5)
SHORTEST, LONGEST = 4, 32
IDLE, EXITS = 60, 3  # s: sem escrever; e com a Esc premida, que sai da projeção
# Pelo sítio da tecla e não pela letra, como o evdev as conta: a fila de cima e o teclado de números, em qualquer idioma.
DIGITS = {code: b'1234567890'[code - 2] for code in range(2, 12)}
DIGITS.update(zip((71, 72, 73, 75, 76, 77, 79, 80, 81, 82), b'7894561230'))
RUB, SEND, QUIT = 14, (28, 96), 1


class Latch:
    def __init__(self):
        self.may, self.locked, self.ours, self.esc = False, False, set(), None
        self.pin = bytearray()
        self.reset()

    def reset(self):
        self.wipe()
        self.phase, self.how, self.left, self.word, self.touched = SHUT, None, 0, '', 0

    def wipe(self):
        for place in range(len(self.pin)):
            self.pin[place] = 0
        self.pin.clear()

    def shows(self):
        return self.phase == SENDING or self.may and self.locked

    def lock(self, locked):
        """O que está à frente lá é o bloqueio, ou já não é. Devolve o que se diz ao agente."""
        was, self.locked = self.locked, locked
        # Com o PIN já enviado espera-se para saber como correu.
        return self.leave() if was and not locked and self.phase != SENDING else None

    def leave(self):
        talking = self.phase in (CHECKING, TYPING)
        self.reset()
        return bytes([DROPS]) if talking else None

    def open(self):
        """Carregou no orbe, ou quer escrever outra vez."""
        if not self.shows() or self.phase not in (SHUT, ENDED):
            return None
        self.reset()
        self.phase = CHECKING
        return bytes([OPENS])

    def take(self, data, now):
        """Do agente."""
        if not data:
            return
        kind, rest = data[0], data[1:]
        if kind == MAY and len(rest) == 1:
            self.may = bool(rest[0])
            if not self.may and self.phase in (CHECKING, TYPING):
                self.reset()
        elif kind == CONFIRMED and self.phase == CHECKING and len(rest) > 1:
            self.phase, self.left, self.word, self.touched = TYPING, rest[0], rest[1:].decode(errors='replace'), now
        elif kind in (WRONG, UNTRIED) and self.phase == SENDING and len(rest) == 1:
            self.phase, self.how, self.left, self.touched = TYPING, kind, rest[0], now
        elif kind in (OPENED, UNSURE, SPENT, UNLINKED, SILENT, FAR, CHANGED) and not rest and self.phase in (CHECKING, TYPING, SENDING):
            self.wipe()
            self.phase, self.how = ENDED, kind

    def put(self, digit, now):
        if self.phase == TYPING and len(self.pin) < LONGEST:
            self.pin.append(digit)
            self.how, self.touched = None, now

    def rub(self, now):
        if self.pin:
            self.pin[-1] = 0
            self.pin.pop()
        self.touched = now

    def send(self):
        """Serve uma só vez: apaga-se ao enviar, esteja certo ou errado."""
        if self.phase != TYPING or len(self.pin) < SHORTEST:
            return None
        said = bytearray([TYPED]) + self.pin
        self.wipe()
        self.phase, self.how = SENDING, None
        return said

    def idle(self, now):
        return self.leave() if self.phase == TYPING and now - self.touched >= IDLE else None

    def let_go(self):
        """A janela perdeu o foco: o largar já não chega cá."""
        self.ours, self.esc = set(), None

    def typed(self, code, stroke, plain, seen, now):
        """De quem é a tecla, e o que se diz ao agente. A escrever, são todas daqui: nenhuma segue para o outro computador."""
        if stroke != DOWN:
            if code not in self.ours:
                return THEIRS, None
            held = code == QUIT and self.esc is not None and now - self.esc >= EXITS
            if stroke == UP:
                self.ours.discard(code)
            return (LEAVES if stroke == HELD and held else OURS), None
        self.ours.discard(code)
        if not seen or self.phase not in (CHECKING, TYPING, SENDING):
            return THEIRS, None
        self.ours.add(code)
        if code == QUIT:
            self.esc = now
            return OURS, None if self.phase == SENDING else self.leave()
        if plain and code in SEND:
            return OURS, self.send()
        if plain and code in DIGITS:
            self.put(DIGITS[code], now)
        elif plain and code == RUB:
            self.rub(now)
        return OURS, None
