# O que a janela tem a dizer: a ligar, sem imagem, como sair, a ligação caída e o que o agente manda.
LATE = 'O outro computador pode estar desligado ou à espera de uma autorização no ecrã dele.'
GRACE, HOLD = 300, 3.0  # s: a contagem toda e a Esc, como no agente
SOON, STEP = 400, 100  # ms: uma Esc curta é para o outro computador e não mostra nada
DWELL = 1000  # ms com o rato parado na base para abrir a doca


class Notes(Wall):
    held = pressing = resting = people = 0
    path, seated = 'Projetado neste monitor', False

    def build_dock(self):
        style = Gtk.CssProvider()
        style.load_from_string(STYLE) if hasattr(style, 'load_from_string') else style.load_from_data(STYLE.encode())
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.window.add_css_class('bn-view')
        self.dock = Dock()
        self.quit = ('Encerrar' if self.projecting else 'Fechar', '', self.window.close, True)
        self.dock.tell('link', scene('A ligar…', THERE, part='spin'))
        if self.projecting:
            motion = Gtk.EventControllerMotion()
            motion.connect('motion', lambda _, x, y: self.rest_at(x, y))
            motion.connect('leave', lambda *_: self.rest_at(-1, -1))
            self.picture.add_controller(motion)
            over = Gtk.EventControllerMotion()
            over.connect('leave', lambda *_: self.dock.tell('menu', None))
            self.dock.add_controller(over)
        return self.dock

    def with_handle(self, picture):
        """Um traço verde ao meio da base: diz que a doca sobe dali. Com ela aberta não faz falta."""
        self.handle = Gtk.Box(halign=Gtk.Align.CENTER, valign=Gtk.Align.END, can_target=False, width_request=80, height_request=4, margin_bottom=4, visible=False)
        self.handle.add_css_class('bn-handle')
        self.dock.connect('notify::reveal-child', lambda dock, _: self.handle.set_visible(not dock.get_reveal_child()))
        whole = Gtk.Overlay(child=picture, vexpand=True)
        whole.add_overlay(self.handle)
        return whole

    def rest_at(self, x, y):
        """Em projeção a doca está escondida: abre com o rato parado ao meio da última linha da imagem."""
        if self.resting:
            GLib.source_remove(self.resting)
            self.resting = 0
        if y >= self.picture.get_height() - 2 and abs(x - self.picture.get_width() / 2) < 90 and not self.input.held:
            self.resting = GLib.timeout_add(DWELL, self.open_menu)
        elif y >= 0 and 'menu' in self.dock.scenes:
            self.dock.tell('menu', None)

    def open_menu(self):
        self.resting = 0
        if self.input.held:  # carregou ali entretanto: o gesto é para o outro computador
            return False
        self.tell_menu()
        return False

    def tell_menu(self):
        here = [self.path] + ([f'{self.people} pessoas'] if self.people > 1 else [])
        self.dock.tell('menu', scene(THERE, ' · '.join(here) + '. Manter Esc 3 segundos também sai.', acts=(self.quit,), small=True))

    def refresh_menu(self):
        """Só escreve se a doca já estiver aberta: nada disto a abre."""
        if 'menu' in self.dock.scenes:
            self.tell_menu()

    def on_path(self, told):
        speed = told.get('ms')
        self.path = told['by'] + ('' if speed is None else f' · {speed} ms' if speed else ' · menos de 1 ms')
        self.refresh_menu()

    def on_crowd(self, told):
        self.people, before, self.seated = len(told.get('people', ())), self.seated, told.get('seated', False)
        if told.get('refused'):
            self.dock.tell('busy', scene(told['refused'], icon='avatar-default-symbolic', small=True), 4)
        elif self.seated and not before:
            self.dock.tell('busy', scene('Está alguém a usá-lo', 'Quem está no computador tem prioridade', 'avatar-default-symbolic', small=True), 4)
        self.refresh_menu()

    def tell_exit(self, _text):
        self.dock.tell('exit', scene('Mantenha Esc para sair', 'Durante 3 segundos', small=True), 10)

    def holding(self, down):
        """A Esc mantida: o anel enche, e quem acaba a projeção é o agente."""
        if self.pressing:
            GLib.source_remove(self.pressing)
            self.pressing = 0
        self.dock.tell('hold', None)
        if down:
            self.held = GLib.get_monotonic_time()
            self.pressing = GLib.timeout_add(SOON, self.fill, True)

    def fill(self, first=False):
        part = (GLib.get_monotonic_time() - self.held) / 1e6 / HOLD
        self.dock.tell('hold', scene('Mantenha Esc para sair', 'Largue para ficar', part=part, small=True))
        if first:
            self.pressing = GLib.timeout_add(STEP, self.fill)
        return not first

    def countdown(self, seconds):
        after = 'este monitor fica livre' if self.projecting else 'a janela fecha'
        self.dock.tell('lost', scene('A ligação caiu', f'Volta sozinha. Se não voltar, {after}.', tone='warn', part=seconds / GRACE, still=True,
                                     clock=f'{seconds // 60}:{seconds % 60:02d}', acts=(('Encerrar agora', '', self.window.close, True),)))
        self.ask_covered()

    def stay(self):
        if 'lost' in self.dock.scenes:
            self.dock.tell('lost', None)
            self.ask_shows()
            self.dock.tell('back', scene('Ligado outra vez', THERE, 'object-select-symbolic', 'good', small=True), 2.6)
        return False

    def late(self):
        """Sem imagem nem erro à vista: diz-se, em vez de ficar uma janela vazia."""
        self.dock.tell('late', scene('Ainda não há imagem', LATE, 'view-conceal-symbolic', acts=(('Tentar de novo', 'main', lambda: self.again('pedido'), True), self.quit)))
        return False

    def seen(self):
        self.dock.tell('late', None)
        return self.dock.tell('link', None)

    def stopped(self):
        self.dock.tell('note', scene('A imagem parou', 'A tentar de novo…', part='spin', small=True, still=True))

    def say(self, words, gone):
        return self.dock.tell('note', scene(words, icon='dialog-information-symbolic', small=True) if words else None, gone)


