# Os avisos por cima da imagem: o que o agente diz e a falta de imagem.
LATE = 'Ainda sem imagem do outro computador. Veja se ele está ligado e se está a pedir autorização no ecrã dele.'


class Notes:
    clearing = 0

    def exits(self, overlay):
        """«Projetar neste monitor»: como sair e, com a ligação caída, quanto falta."""
        self.hint = Gtk.Label(wrap=True, halign=Gtk.Align.CENTER, valign=Gtk.Align.START, margin_top=16, visible=False)
        self.hint.add_css_class('osd')
        self.left = Gtk.Label(wrap=True, margin_top=12, margin_start=16, margin_end=16)
        button = Gtk.Button(label='Encerrar agora', halign=Gtk.Align.CENTER, margin_bottom=12)
        button.connect('clicked', lambda *_: self.window.close())
        self.leave = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, halign=Gtk.Align.CENTER, valign=Gtk.Align.END,
                             margin_bottom=48, visible=False)
        self.leave.add_css_class('osd')
        self.leave.append(self.left)
        self.leave.append(button)
        overlay.add_overlay(self.hint)
        overlay.add_overlay(self.leave)

    def tell_exit(self, text):
        self.hint.set_label(text)
        self.hint.set_visible(True)
        GLib.timeout_add_seconds(10, lambda: self.hint.set_visible(False) and False)

    def countdown(self, seconds):
        self.left.set_label(f'A ligação caiu. A projeção encerra em {seconds // 60}:{seconds % 60:02d}.')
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


