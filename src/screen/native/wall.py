# O aviso de que o outro tem um UAC ou o bloqueio à frente: uma faixa ao cimo, para não tapar a imagem.
# O nome vem do título da janela, sem a marca dos visores nem outros carateres que não se veem.
THERE = ''.join(filter(str.isprintable, TITLE))[:40]
UNSEEN = f'Autorização à espera em {THERE}', f'O Windows pede uma autorização ou está bloqueado. Responda em {THERE}.'
ASKED = f'Pedido de administrador em {THERE}', f'Aqui só o pode abortar. Para aceitar, responda em {THERE} ou entre lá com o rato pela borda do ecrã.'
REFUSING = 'A abortar o pedido…', f'À espera de que {THERE} o feche.'
KEPT = 'O pedido continua aberto', f'{THERE} não aceitou abortar. Responda lá, ou autorize lá este computador.'
# O ajudante não aceita nada nos primeiros instantes de um pedido.
READY, ANSWER = 1000, 3

WALL_STYLE = """
.bn-wall { background-color: rgba(24, 26, 33, 0.94); color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 20px;
  padding: 14px 16px 14px 18px; box-shadow: 0 12px 36px rgba(0, 0, 0, 0.42); }
.bn-shield { background-color: rgba(255, 180, 84, 0.16); color: #ffb454; border-radius: 14px; padding: 11px; }
.bn-wall-title { font-size: 17px; font-weight: 700; }
.bn-wall-note { font-size: 14px; color: #c3c6ce; }
.bn-wall button { min-height: 0; padding: 10px 18px; border: none; border-radius: 12px; font-size: 14px; font-weight: 700; box-shadow: none;
  background: rgba(255, 255, 255, 0.10); color: #ffffff; }
.bn-wall button:hover { background: rgba(255, 255, 255, 0.18); }
.bn-wall button.bn-abort { background: #e5484d; }
.bn-wall button.bn-abort:hover { background: #f2555a; }
.bn-wall button:disabled { opacity: 0.5; }
"""


class Wall:
    hiding = trying = 0
    refusable = False

    def build_wall(self, overlay):
        icon = Gtk.Image(icon_name='security-high-symbolic', pixel_size=24, valign=Gtk.Align.CENTER)
        icon.add_css_class('bn-shield')
        self.wall_title = Gtk.Label(xalign=0, wrap=True)
        self.wall_title.add_css_class('bn-wall-title')
        self.wall_note = Gtk.Label(xalign=0, wrap=True, max_width_chars=44)
        self.wall_note.add_css_class('bn-wall-note')
        words = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, valign=Gtk.Align.CENTER, hexpand=True)
        words.append(self.wall_title)
        words.append(self.wall_note)
        # Sem foco: o teclado continua a ir para o outro computador, e um Enter não carrega aqui.
        self.abort = Gtk.Button(label='Abortar pedido', valign=Gtk.Align.CENTER, can_focus=False, visible=False)
        self.abort.add_css_class('bn-abort')
        self.abort.connect('clicked', self.refuse)
        end = Gtk.Button(label='Encerrar projeção' if self.projecting else 'Fechar janela', valign=Gtk.Align.CENTER, can_focus=False)
        end.connect('clicked', lambda *_: self.window.close())
        card = Gtk.Box(spacing=14)
        card.add_css_class('bn-wall')
        for part in (icon, words, self.abort, end):
            card.append(part)
        # A margem deixa a sombra inteira.
        for side in ('top', 'bottom', 'start', 'end'):
            card.set_property(f'margin-{side}', 24)
        self.wall = Gtk.Revealer(child=card, halign=Gtk.Align.CENTER, valign=Gtk.Align.START,
                                 transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN, transition_duration=220)
        self.wall_says(UNSEEN)
        overlay.add_overlay(self.wall)

    def wall_says(self, words):
        self.wall_title.set_label(words[0])
        self.wall_note.set_label(words[1])

    def may_refuse(self, may):
        """O agente diz se há um pedido que daqui se pode recusar."""
        if may == self.refusable:
            return
        self.refusable = may
        self.stop_trying()
        self.abort.set_visible(may)
        self.abort.set_sensitive(False)
        self.wall_says(ASKED if may else UNSEEN)
        if may:
            self.trying = GLib.timeout_add(READY, self.ready)

    def stop_trying(self):
        if self.trying:
            GLib.source_remove(self.trying)
            self.trying = 0

    def ready(self):
        self.trying = 0
        self.abort.set_sensitive(True)
        return False

    def refuse(self, *_):
        self.stop_trying()
        self.link.send(UAC_REFUSE)
        self.abort.set_sensitive(False)
        self.wall_says(REFUSING)
        self.trying = GLib.timeout_add_seconds(ANSWER, self.kept)

    def kept(self):
        self.wall_says(KEPT)
        return self.ready()

    def unseen(self, seconds):
        """O outro tem um UAC ou o bloqueio à frente: repete-o enquanto durar."""
        if self.hiding:
            GLib.source_remove(self.hiding)
            self.hiding = 0
        if seconds:
            self.hiding = GLib.timeout_add_seconds(seconds, self.seen_again)
            self.wall.set_reveal_child(True)
        elif self.wall.get_reveal_child():
            self.seen_again()

    def seen_again(self):
        """A imagem que ficou é a do ecrã seguro até algo mudar lá: pede-se uma inteira."""
        self.hiding = 0
        self.may_refuse(False)
        self.wall.set_reveal_child(False)
        self.asked = 0.0  # dois UAC seguidos: o segundo também conta
        self.again('fim do ecrã seguro')
        return False


