# O tamanho da janela do visor: a proporção da origem, e o que a pessoa lhe fizer vai para lá.
ASKS = 1.0  # s depois de mexer no tamanho em que o que o sistema fizer não conta como pedido


class Shape:
    def follow(self, width, height):
        """A janela toma o tamanho da de origem, sem passar do ecrã daqui."""
        if self.projecting or (width, height) == self.size:
            return
        self.size = width, height
        scale = self.window.get_scale_factor()
        self.shape(min(1 / scale, 0.9 * self.screen[0] / width, 0.85 * self.screen[1] / height))

    def shape(self, fit=None):
        """Na proporção da origem; sem `fit`, dentro do que a pessoa deixou."""
        if self.size is None or self.window.is_maximized() or self.window.is_fullscreen():
            return False
        (width, height), (wide, high) = self.size, self.content()
        fit = fit or min(wide / width, high / height)
        if (round(width * fit), round(height * fit)) != (wide, high):
            bar = max(0, self.window.get_height() - high)
            self.hush()
            self.window.set_default_size(round(width * fit), round(height * fit) + bar)
        return False

    def hush(self):
        """O que mudar agora foi este programa que pediu: espera-se e toma-se nota."""
        self.expected = None
        if self.settling:
            GLib.source_remove(self.settling)
        self.settling = GLib.timeout_add(int(ASKS * 1000), self.settled)

    def content(self):
        # A doca empresta-se à imagem: abrir ou fechar não muda o tamanho pedido à origem.
        return self.picture.get_width(), self.picture.get_height() + self.dock.tall()

    def settled(self):
        self.settling, self.expected = 0, self.content()
        return False

    def resized(self):
        if self.expected is None:
            return
        if self.settling:
            GLib.source_remove(self.settling)
        self.settling = GLib.timeout_add(200, self.ask_size)

    def ask_size(self):
        self.settling = 0
        content = self.content()
        if content != self.expected:
            self.expected = content
            scale = self.window.get_scale_factor()
            self.link.send(RESIZE, struct.pack('>HH', *(min(65535, side * scale) for side in content)))
            # A origem pode não aceitar essa forma: volta-se à dela.
            GLib.timeout_add(1500, self.shape)
        return False


