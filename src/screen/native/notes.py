# Os avisos por cima da imagem: o que o agente diz e a falta de imagem.
LATE = 'Ainda sem imagem do outro computador. Veja se ele está ligado e se está a pedir autorização no ecrã dele.'

# O que o Windows não deixa ir na imagem.
UNSEEN = 'Autorização à espera no outro computador', \
    'O Windows pede uma autorização de administrador, ou o ecrã está bloqueado. Por segurança, isso não aparece aqui: responda no próprio computador.'

# O aviso da ligação caída: o ecrã escurece e o cartão fica ao centro.
STYLE = """
.bn-scrim { background-color: rgba(8, 9, 12, 0.72); }
.bn-card { background-color: #1b1d23; color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.10); border-radius: 22px;
  padding: 34px 44px; box-shadow: 0 24px 70px rgba(0, 0, 0, 0.55); }
.bn-title { font-size: 26px; font-weight: 800; }
.bn-count { font-size: 76px; font-weight: 800; color: #ffb454; font-feature-settings: "tnum"; }
.bn-note { font-size: 17px; font-weight: 500; color: #c3c6ce; }
button.bn-end { margin-top: 16px; padding: 13px 34px; border: none; border-radius: 14px; background: #ffffff; color: #14161b;
  font-size: 17px; font-weight: 800; box-shadow: none; }
button.bn-end:hover { background: #dfe6ff; }
"""


def styled(widget, name):
    widget.add_css_class(name)
    return widget


class Notes:
    clearing = hiding = 0

    def exits(self, overlay):
        """«Projetar neste monitor»: como sair e, com a ligação caída, quanto falta."""
        self.hint = Gtk.Label(wrap=True, halign=Gtk.Align.CENTER, valign=Gtk.Align.START, margin_top=16, visible=False)
        self.hint.add_css_class('osd')
        style = Gtk.CssProvider()
        style.load_from_data(STYLE.encode()) if not hasattr(style, 'load_from_string') else style.load_from_string(STYLE)
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.left = styled(Gtk.Label(), 'bn-count')
        button = styled(Gtk.Button(label='Encerrar agora', halign=Gtk.Align.CENTER), 'bn-end')
        button.connect('clicked', lambda *_: self.window.close())
        card = styled(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER,
                              hexpand=True, vexpand=True), 'bn-card')
        for part in (styled(Gtk.Label(label='A ligação caiu'), 'bn-title'), self.left,
                     styled(Gtk.Label(label='A projeção encerra quando a contagem acabar.'), 'bn-note'), button):
            card.append(part)
        self.leave = styled(Gtk.Box(visible=False), 'bn-scrim')
        self.leave.append(card)
        overlay.add_overlay(self.hint)
        overlay.add_overlay(self.leave)
        self.wall = styled(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, halign=Gtk.Align.CENTER,
                                   valign=Gtk.Align.CENTER, can_target=False, visible=False), 'bn-card')
        for text, name in zip(UNSEEN, ('bn-title', 'bn-note')):
            self.wall.append(styled(Gtk.Label(label=text, wrap=True, max_width_chars=46, justify=Gtk.Justification.CENTER), name))
        overlay.add_overlay(self.wall)

    def tell_exit(self, text):
        self.hint.set_label(text)
        self.hint.set_visible(True)
        GLib.timeout_add_seconds(10, lambda: self.hint.set_visible(False) and False)

    def unseen(self, seconds):
        """O outro tem um UAC ou o bloqueio à frente: repete-o enquanto durar."""
        if self.hiding:
            GLib.source_remove(self.hiding)
            self.hiding = 0
        if seconds:
            self.hiding = GLib.timeout_add_seconds(seconds, self.seen_again)
            self.wall.set_visible(True)
        elif self.wall.get_visible():
            self.seen_again()

    def seen_again(self):
        """A imagem que ficou é a do ecrã seguro, preta, até algo mudar lá: pede-se uma inteira."""
        self.hiding = 0
        self.wall.set_visible(False)
        self.asked = 0.0  # dois UAC seguidos: o segundo também conta
        self.again('fim do ecrã seguro')
        return False

    def countdown(self, seconds):
        self.left.set_label(f'{seconds // 60}:{seconds % 60:02d}')
        self.leave.set_visible(True)

    def stay(self):
        self.leave.set_visible(False)
        return False

    def late(self):
        """Sem imagem nem erro à vista: diz-se, em vez de ficar uma janela vazia."""
        if not self.note.get_visible():
            self.say(LATE, 0)
        return False

    def seen(self):
        if self.note.get_label() == LATE:
            self.say('', 0)
        return False

    def say(self, text, gone):
        if self.clearing:
            GLib.source_remove(self.clearing)
            self.clearing = 0
        self.note.set_label(text)
        self.note.set_visible(bool(text))
        if gone:
            self.clearing = GLib.timeout_add_seconds(gone, self.clear)
        return False

    def clear(self):
        self.clearing = 0
        self.note.set_visible(False)
        return False


