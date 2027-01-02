# O orbe é o fecho: ao meio da doca, com um ponto à volta por cada algarismo escrito. Os pontos dizem quantos, nunca quais.
import math

ACROSS, DISC = 196, 138  # px: com os pontos, e o orbe
LEAST = 6  # pontos à vista antes de escrever


def round_dots(count, wrong):
    """Um círculo com os pontos; `None` no lugar de quantos: o tracejado de quem espera um clique."""
    if count is None:
        return '<circle cx="50" cy="50" r="44" fill="none" stroke="#1fc98b" stroke-opacity=".6" stroke-width="1.2" stroke-dasharray="4 3.2"/>'
    every, drawn_ = max(LEAST, count), []
    for place in range(every):
        angle = 2 * math.pi * place / every
        x, y = 50 + 44 * math.sin(angle), 50 - 44 * math.cos(angle)
        full, color = place < count, TONES['bad'] if wrong else '#8a93a3'
        drawn_.append(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{min(3.4, 110 / every):.2f}" ' + ('fill="#1fc98b"/>' if full else f'fill="none" stroke="{color}" stroke-width="1"/>'))
    return ''.join(drawn_)


class Face(Gtk.CenterBox):
    """`press`: carregou no orbe; `key`: no teclado, um algarismo ou `None` para apagar o último."""

    def __init__(self, press, key):
        super().__init__(halign=Gtk.Align.CENTER, visible=False)
        self.add_css_class('bn-face')
        self.title, self.about, self.safe = text('bn-title'), text('bn-note', max_width_chars=34), text('bn-proof')
        words = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, valign=Gtk.Align.CENTER)
        self.orb, self.dots = Orb(), Gtk.Image(can_target=False, pixel_size=ACROSS)
        lock = Gtk.Overlay(child=Gtk.Box(width_request=ACROSS, height_request=ACROSS), halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.hit = Gtk.Button(child=self.orb, can_focus=False, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.hit.add_css_class('bn-hit')
        self.hit.connect('clicked', lambda *_: press())
        lock.add_overlay(self.hit)
        lock.add_overlay(self.dots)
        self.tap = text('bn-tap')
        self.buttons, self.row = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, valign=Gtk.Align.CENTER), Gtk.Box(spacing=8)
        self.pad = self.keys(key)
        self.more = Gtk.Button(can_focus=False, halign=Gtk.Align.START)
        self.more.connect('clicked', lambda *_: self.spread(not self.pad.get_visible()))
        for part in (self.title, self.about, self.safe):
            words.append(part)
        for part in (self.tap, self.pad, self.more, self.row):
            self.buttons.append(part)
        sides = Gtk.SizeGroup(mode=Gtk.SizeGroupMode.HORIZONTAL)
        for side in (words, self.buttons):
            side.set_size_request(330, -1)
            sides.add_widget(side)
        self.set_start_widget(words)
        self.set_center_widget(lock)
        self.set_end_widget(self.buttons)
        self.acts = self.ring = None
        self.spread(False)

    def keys(self, key):
        grid = Gtk.Grid(row_spacing=6, column_spacing=6)
        for place, name in enumerate('123456789 0⌫'):
            if name != ' ':
                button = Gtk.Button(label=name, can_focus=False, width_request=58)
                button.connect('clicked', lambda _, name=name: key(None if name == '⌫' else ord(name)))
                button.add_css_class('bn-key')
                grid.attach(button, place % 3, place // 3, 1, 1)
        return grid

    def spread(self, open_):
        self.pad.set_visible(open_)
        self.more.set_label('Esconder teclado' if open_ else 'Mostrar teclado')

    def show(self, title, about, tone, icon, acts, tap='', safe='', count=None, calls=False, spins=False, wrong=False, pad=False):
        for label, words in ((self.title, title), (self.about, about), (self.tap, tap), (self.safe, safe)):
            label.set_label(words)
            label.set_visible(bool(words))
        self.orb.show('spin' if spins else None, icon, tone, DISC)
        self.hit.set_can_target(calls)
        ring = (count, wrong) if calls or count is not None else None
        if ring != self.ring:
            self.ring = ring
            self.dots.set_visible(ring is not None)
            if ring:
                self.dots.set_from_paintable(drawn(round_dots(count, wrong)))
        self.more.set_visible(pad)
        if not pad:
            self.spread(False)
        look = [act[:2] for act in acts]
        if look != self.acts:
            self.acts = look
            while old := self.row.get_first_child():
                self.row.remove(old)
            for words, style, act in acts:
                button = Gtk.Button(label=words, can_focus=False)
                button.connect('clicked', lambda _, act=act: act())
                if style:
                    button.add_css_class(f'bn-{style}')
                self.row.append(button)
