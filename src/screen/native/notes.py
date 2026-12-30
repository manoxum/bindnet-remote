# Os avisos por cima da imagem: o que o agente diz e a falta de imagem.
LATE = 'Ainda sem imagem do outro computador. Veja se ele está ligado e se está a pedir autorização no ecrã dele.'


class Notes:
    clearing = 0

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


