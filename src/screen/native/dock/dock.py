# A doca: a base da janela é do Bindnet. O que há para dizer sobe daí e a imagem encolhe para lhe dar
# lugar, sem nunca ficar tapada. Sem nada a dizer, a doca não ocupa espaço nenhum.
THERE = ''.join(filter(str.isprintable, TITLE))[:40]  # sem a marca dos visores nem outros carateres que não se veem
ORDER = 'lost', 'wall', 'hold', 'back', 'note', 'busy', 'late', 'link', 'exit', 'menu'  # de cada vez vê-se a mais urgente


def scene(title, note='', icon='', tone='', part=None, clock='', acts=(), small=False, still=False):
    """`acts`: (texto, estilo, o que faz, se já se pode carregar); `still`: a imagem que se vê já passou."""
    return dict(title=title, note=note, icon=icon, tone=tone, part=part, clock=clock, acts=acts, small=small, still=still)


def bright():
    schema = Gio.SettingsSchemaSource.get_default()
    found = schema and schema.lookup('org.gnome.desktop.interface', True)
    return bool(found and found.has_key('color-scheme') and Gio.Settings(schema_id='org.gnome.desktop.interface').get_string('color-scheme') == 'prefer-light')


def text(name, **more):
    label = Gtk.Label(xalign=0, wrap=True, **more)
    label.add_css_class(name)
    return label


class Dock(Gtk.Revealer):
    dim = staticmethod(lambda still: None)

    def __init__(self):
        super().__init__(transition_type=Gtk.RevealerTransitionType.SLIDE_UP, transition_duration=220, visible=False)
        self.scenes, self.timers, self.acts = {}, {}, None
        self.orb, self.clock = Orb(), text('bn-clock')
        self.title, self.about = text('bn-title'), text('bn-note', max_width_chars=64)
        words = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3, valign=Gtk.Align.CENTER)
        words.append(self.title)
        words.append(self.about)
        self.buttons = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, valign=Gtk.Align.CENTER)
        self.row = Gtk.Box(spacing=26, halign=Gtk.Align.CENTER)
        for part in (self.orb, self.clock, words, self.buttons):
            self.row.append(part)
        whole = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        whole.append(self.row)
        whole.add_css_class('bn-dock')
        if bright():
            whole.add_css_class('bn-light')
        self.set_child(whole)
        self.connect('notify::child-revealed', lambda *_: self.get_child_revealed() or self.get_reveal_child() or self.set_visible(False))

    def tell(self, key, what, seconds=0):
        """Mostra, ou com `None` retira, uma cena; com `seconds`, sai sozinha."""
        if key in self.timers:
            GLib.source_remove(self.timers.pop(key))
        if what:
            self.scenes[key] = what
            if seconds:
                self.timers[key] = GLib.timeout_add(int(seconds * 1000), self.expire, key)
        elif self.scenes.pop(key, None) is None:
            return False
        self.draw()
        return False

    def expire(self, key):
        self.timers.pop(key, None)
        return self.tell(key, None)

    def draw(self):
        top = next((self.scenes[key] for key in ORDER if key in self.scenes), None)
        self.dim(bool(top and top['still']))
        if top is None:
            return self.set_reveal_child(False)
        small = top['small']
        self.row.remove_css_class('bn-sheet' if small else 'bn-line')
        self.row.add_css_class('bn-line' if small else 'bn-sheet')
        self.orb.show(top['part'], top['icon'], top['tone'], 60 if small else 112)
        for label, words in ((self.title, top['title']), (self.about, top['note']), (self.clock, top['clock'])):
            label.set_label(words)
            label.set_visible(bool(words))
        self.offer(top['acts'], small)
        self.set_visible(True)
        self.set_reveal_child(True)

    def offer(self, acts, small):
        # Os mesmos botões ficam no lugar: refazê-los a cada segundo perdia um clique a meio.
        look = [(words, style, ready) for words, style, _, ready in acts]
        if look == self.acts:
            return
        self.acts = look
        while old := self.buttons.get_first_child():
            self.buttons.remove(old)
        self.buttons.set_visible(bool(acts))
        for words, style, act, ready in acts:
            # Sem foco: o teclado continua a ir para o outro computador, e um Enter não carrega aqui.
            button = Gtk.Button(label=words, can_focus=False, sensitive=ready)
            button.connect('clicked', lambda _, act=act: act())
            if style:
                button.add_css_class(f'bn-{style}')
            self.buttons.append(button)

    def tall(self):
        return self.get_height() if self.get_visible() else 0


