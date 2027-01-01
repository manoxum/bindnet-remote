# A janela de «Projetar neste monitor» fica no monitor escolhido. Mudada a disposição dos ecrãs, o
# sistema leva-a para outro, e tapava o deste computador.
CALM = 300  # ms sem mais mudanças: o sistema retira e volta a pôr os monitores um a um
REST = 1.5  # s sem avisos depois de voltar: o que vier a seguir é uma mudança nova
TRIES = 5  # seguidas: se o sistema teimar noutro, não se fica a lutar com ele


class Pin:
    def find_monitor(self, monitors):
        """O monitor escolhido na grelha, pelo nome que o GNOME lhe dá; sem ele, o principal."""
        return self.chosen(monitors) or monitors.get_item(0)

    def chosen(self, monitors):
        return next((monitor for monitor in monitors if monitor.get_connector() == MONITOR), None)

    def pin(self, monitors, screen):
        self.monitors, self.checking, self.tries, self.returned = monitors, 0, 0, 0.0
        self.window.fullscreen_on_monitor(screen)
        monitors.connect('items-changed', lambda *_: self.moved())
        self.window.connect('realize', lambda window: self.follow_surface(window.get_surface()))

    def follow_surface(self, surface):
        surface.connect('enter-monitor', lambda *_: self.moved())
        surface.connect('leave-monitor', lambda *_: self.moved())

    def moved(self):
        # Os avisos logo a seguir a uma volta são dela, e não uma mudança nova.
        if GLib.get_monotonic_time() / 1e6 - self.returned > REST:
            self.tries = 0
        self.check_later()

    def check_later(self):
        if self.checking:
            GLib.source_remove(self.checking)
        self.checking = GLib.timeout_add(CALM, self.back)

    def back(self):
        """Está noutro monitor: volta ao seu. Com o seu desligado, espera que ele volte."""
        self.checking = 0
        surface, own = self.window.get_surface(), self.chosen(self.monitors)
        if surface is None or own is None or self.tries >= TRIES:
            return False
        here = Gdk.Display.get_default().get_monitor_at_surface(surface)
        if here is None or here.get_connector() != MONITOR or not self.window.is_fullscreen():
            self.tries, self.returned = self.tries + 1, GLib.get_monotonic_time() / 1e6
            print(f'visor: a projeção volta ao monitor {MONITOR}', file=sys.stderr, flush=True)
            self.window.fullscreen_on_monitor(own)
            self.check_later()
        return False


