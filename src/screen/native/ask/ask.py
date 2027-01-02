# Um pedido de UAC que se vê e se responde aqui: o que se mostra e quando conta o que a pessoa faz. Puro, sem janelas, e com
# as mesmas esperas da janela do Windows (`screen/win/show/notes/ask`), que têm folga sobre as do ajudante.
GONE, PICTURE, IDENTITY, UNKNOWN, AGAIN, LOCAL = range(6)  # como em `wire/pane.rs`
SHOWN, ARM, CLICK, PRESS, THERE_I_GO = 1, 2, 3, 4, 5  # como em `uac/src/view/answer/reply.rs`
ENTER, ESCAPE, TAB = range(3)
SEEN, ARMING, ARMED = range(3)
ARMS = 1.3  # s de «Responder» até contar: os 800 ms do ajudante e a idade que uma resposta possa ter
LASTS = 120  # s que o Windows espera por uma resposta
SLOWER, SLOWEST = .4, 1.2  # o que se junta às esperas de cada vez que lá não contou, e até quanto


class Shot:
    """Uma imagem do pedido. Não diz o que mostra a quem a escreva num registo."""
    def __init__(self, id, number, size, word, pixels):
        self.id, self.number, self.size, self.word, self.pixels = id, number, size, word, pixels


def read_picture(data):
    """`(número, idade, tamanho, palavra, pontos)`; `None` se não vier inteira e certa."""
    if len(data) < 10:
        return None
    number, age, width, height, length = struct.unpack_from('>IBHHB', data)
    pixels = data[10 + length:]
    try:
        word = data[10:10 + length].decode()
    except UnicodeDecodeError:
        return None
    return (number, age, (width, height), word, pixels) if width and height and len(pixels) == width * height * 3 else None


class Ask(Hand):
    linkable, made, slack = False, 0, 0.0

    def __init__(self):
        self.keys = []
        self.reset()

    def reset(self):
        """As teclas ainda premidas continuam a ser daqui: se não, a repetição delas chegava lá como nova."""
        self.shot = self.since = self.painted = self.acted = self.touched = self.trouble = None
        self.phase, self.still = SEEN, Still()
        self.told = self.restart = self.due = self.cramped = self.refused = self.moving = self.local = False

    def busy(self):
        return self.shot is not None or self.trouble is not None

    def take(self, data, now):
        kind, rest = data[0] if data else -1, data[1:]
        if kind == PICTURE:
            picture = read_picture(rest)
            if picture:
                self.arrived(picture, now)
        elif rest:
            return
        elif kind == AGAIN and self.shot:
            self.refused, self.moving, self.slack = True, False, min(self.slack + SLOWER, SLOWEST)
            self.still.forget()
            if self.painted is not None:
                self.still.seen(now)
        elif kind == LOCAL:
            self.local, self.touched = self.shot is not None, None
        elif kind in (IDENTITY, UNKNOWN):
            self.reset()
            self.trouble, self.since = kind, now
        elif kind == GONE and self.trouble is None:
            # A última resposta contou: a ligação já não é tão lenta.
            if self.acted is not None and not self.refused:
                self.slack = max(0, self.slack - SLOWER)
            self.reset()

    def arrived(self, picture, now):
        number, age, size, word, pixels = picture
        # Os botões mudaram de sítio: a espera recomeça, como lá.
        if self.phase != SEEN and self.shot.size != size:
            self.phase, self.restart, self.due = ARMING, True, False
        # O tempo é o deste pedido: nem o de outro que correu mal, nem de novo se a ligação caiu e voltou.
        if self.shot is None:
            self.since = now - age
        self.made += 1
        shot = Shot(self.made, number, size, word, pixels)
        self.still.arrived(self.shot, shot)
        self.shot = shot
        self.painted, self.told, self.touched, self.trouble = None, False, None, None

    def paint(self, id, now):
        """Esta imagem está no monitor, inteira. `False`: já se sabia, ou é outra."""
        if self.painted is not None or self.cramped or not self.shot or self.shot.id != id:
            return False
        self.painted = now
        self.still.seen(now)
        if self.due:
            self.phase, self.due = ARMED, False
        return True

    def say(self, kind, *rest):
        return struct.pack('>BI', kind, self.shot.number) + b''.join(rest)

    def shown(self):
        """O que falta dizer ao ajudante: «vi esta imagem», uma só vez por imagem."""
        if self.painted is None or self.told:
            return None
        self.told = True
        return self.say(SHOWN)

    def hidden(self):
        """Outra coisa tapou o pedido, ou ele deixou de caber: o que se veja depois volta a pedir «Responder»."""
        self.phase, self.painted, self.touched = SEEN, None, None
        self.restart = self.due = self.moving = False
        self.still.forget()
        for held in self.keys:
            held.counts = False

    def fits(self, fits):
        """Se a imagem cabe na doca sem ficar ilegível."""
        if not fits and not self.cramped:
            self.hidden()
        self.cramped = not fits

    def arm(self):
        """«Responder»."""
        if self.phase != SEEN or self.painted is None:
            return None
        self.phase, self.refused, self.moving = ARMING, False, False
        return self.say(ARM)

    def restarts(self):
        """A espera conta-se de novo a partir de agora: a imagem mudou de tamanho e acabou de se ver."""
        again = self.painted is not None and self.restart
        self.restart = self.restart and not again
        return again

    def armed(self):
        """Passou a espera. Com uma imagem nova por mostrar, fica para quando se vir."""
        if self.phase == ARMING and not self.restart:
            self.due = self.painted is None
            self.phase = ARMING if self.due else ARMED

    def understood(self):
        self.trouble = None

    def nothing_there(self):
        """O outro computador já não tem nada à frente. Não saber o resultado continua a importar."""
        if self.trouble == IDENTITY:
            self.trouble = None

    def expire(self, now):
        if self.since is not None and now - self.since >= LASTS:
            self.nothing_there()
