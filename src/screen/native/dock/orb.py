# O orbe do Bindnet: o disco claro com o logótipo. À volta, um anel diz quanto falta ou que se está a
# trabalhar; ao canto, um sinal diz o que se passa. Desenha-se uma vez por mudança, nunca por imagem.
LOGO = ('<mask id="a" maskUnits="userSpaceOnUse" x="0" y="0" width="120" height="120"><rect width="120" height="120" fill="#fff"/>'
        '<path d="M56.41 68.43A54 54 0 0 1 43.24 6.16" stroke="#000" stroke-width="19" fill="none"/></mask>'
        '<mask id="b" maskUnits="userSpaceOnUse" x="0" y="0" width="120" height="120"><rect width="120" height="120" fill="#fff"/>'
        '<path d="M63.59 51.57A54 54 0 0 1 76.76 113.84" stroke="#000" stroke-width="19" fill="none"/></mask>'
        '<circle cx="60" cy="60" r="74" fill="#F4F8F5" stroke="#1E8A64" stroke-opacity=".35" stroke-width="2"/><g fill="none" stroke-width="12" stroke-linecap="round">'
        '<g mask="url(#a)"><path d="M22 38.73A54 54 0 0 1 66.09 53.91A54 54 0 0 1 81.27 98" stroke="#0B2B24"/></g>'
        '<g mask="url(#b)"><path d="M98 81.27A54 54 0 0 1 53.91 66.09A54 54 0 0 1 38.73 22" stroke="#1E8A64"/></g></g>'
        '<circle cx="28.48" cy="91.52" r="11" fill="#B8F24A"/><circle cx="91.52" cy="28.48" r="11" fill="#0B2B24"/>')
TONES = {'good': '#1fc98b', 'warn': '#ffb454', 'bad': '#f0616a'}
ROUND = 2 * 3.14159 * 46


def drawn(body):
    """Uma textura de 100 por 100 unidades, com pontos que cheguem para um ecrã de alta densidade."""
    source = f'<svg xmlns="http://www.w3.org/2000/svg" width="288" height="288" viewBox="0 0 100 100">{body}</svg>'
    return Gdk.Texture.new_from_bytes(GLib.Bytes.new(source.encode()))


class Orb(Gtk.Overlay):
    def __init__(self):
        super().__init__(halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.disc = Gtk.Image(paintable=drawn(f'<svg x="14" y="14" width="72" height="72" viewBox="-16 -16 152 152">{LOGO}</svg>'), can_target=False)
        self.ring = Gtk.Image(can_target=False)
        self.sign = Gtk.Image(halign=Gtk.Align.END, valign=Gtk.Align.END)
        self.sign.add_css_class('bn-sign')
        self.set_child(self.disc)
        self.add_overlay(self.ring)
        self.add_overlay(self.sign)
        self.now = None

    def show(self, part, icon, tone, size):
        """`part`: de 0 a 1, `'spin'` enquanto se trabalha, ou nada."""
        part = part if part in (None, 'spin') else round(max(0, min(1, part)), 3)
        if (part, icon, tone, size) == self.now:
            return
        self.now = part, icon, tone, size
        self.disc.set_pixel_size(size)
        self.ring.set_pixel_size(size)
        self.ring.set_visible(part is not None)
        (self.ring.add_css_class if part == 'spin' else self.ring.remove_css_class)('bn-spin')
        if part is not None:
            filled, color = .28 if part == 'spin' else part, TONES['warn' if tone == 'warn' else 'good']
            circle = '<circle cx="50" cy="50" r="46" fill="none" stroke-width="3.5" stroke="'
            self.ring.set_from_paintable(drawn(f'{circle}#8a93a3" stroke-opacity=".28"/>{circle}{color}" stroke-linecap="round" '
                                          f'stroke-dasharray="{filled * ROUND:.1f} {ROUND + 1:.1f}" transform="rotate(-90 50 50)"/>'))
        self.sign.set_visible(bool(icon))
        if icon:
            self.sign.set_from_icon_name(icon)
            self.sign.set_pixel_size(max(12, size // 7))
            for name in TONES:
                (self.sign.add_css_class if name == tone else self.sign.remove_css_class)(f'bn-{name}')


