# A imagem de um pedido na doca, com a prova ao pé. Diz quando ficou à vista, inteira, e onde se carregou nela.
DRAG = 4  # px: largar mais longe do que isto é arrastar, e não responde
FRAMES = 3  # desenhos seguidos com a doca toda em cima até se contar como vista


class Sheet(Gtk.Box):
    shot = armed = down = None
    frames = watching = 0

    def __init__(self, painted, touched, clicked):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=8, valign=Gtk.Align.CENTER, visible=False)
        self.painted = painted
        self.picture = Gtk.Picture(content_fit=Gtk.ContentFit.FILL, halign=Gtk.Align.END, can_shrink=True)
        self.proof = text('bn-proof', halign=Gtk.Align.END)
        self.append(self.picture)
        self.append(self.proof)
        click = Gtk.GestureClick(button=1)
        click.connect('pressed', lambda _g, _n, x, y: self.press(touched, x, y))
        click.connect('released', lambda _g, _n, x, y: self.release(clicked, x, y))
        self.picture.add_controller(click)

    def show(self, shot, proof, by, armed):
        self.armed = armed
        if not shot:
            self.shot = None
            return self.picture.set_paintable(None)
        self.proof.set_label(proof)
        self.picture.set_size_request(max(1, round(shot.size[0] * by)), max(1, round(shot.size[1] * by)))
        self.picture.set_cursor(Gdk.Cursor.new_from_name('pointer' if armed else 'default', None))
        if self.shot is None or self.shot.id != shot.id:
            self.shot, self.frames = shot, 0
            self.picture.set_paintable(Gdk.MemoryTexture.new(*shot.size, Gdk.MemoryFormat.B8G8R8, GLib.Bytes.new(shot.pixels), shot.size[0] * 3))
        # Também depois de ter estado tapado: a mesma imagem volta a contar-se do início.
        if not self.watching:
            self.watching = self.picture.add_tick_callback(self.drawn)

    def whole(self):
        """Está toda dentro da janela, e a doca já acabou de subir."""
        window, dock = self.get_root(), self.get_ancestor(Dock)
        if not (self.shot and self.picture.get_mapped() and dock and dock.get_child_revealed() and window):
            return False
        found, place = self.picture.compute_bounds(window)
        # Meio ponto de folga: as posições de uma janela centrada não são inteiras.
        return (found and place.get_x() >= -.5 and place.get_y() >= -.5 and place.get_x() + place.get_width() <= window.get_width() + .5
                and place.get_y() + place.get_height() <= window.get_height() + .5)

    def drawn(self, *_):
        if not self.shot:
            self.watching = self.frames = 0
            return False
        self.frames = self.frames + 1 if self.whole() else 0
        if self.frames < FRAMES:
            return True
        self.watching = self.frames = 0
        self.painted(self.shot.id)
        return False

    def press(self, touched, x, y):
        self.down = x, y
        self.at(touched, x, y)

    def release(self, clicked, x, y):
        down, self.down = self.down, None
        if down and max(abs(x - down[0]), abs(y - down[1])) <= DRAG:
            self.at(clicked, x, y)

    def at(self, act, x, y):
        wide, tall = self.picture.get_width(), self.picture.get_height()
        if self.shot and self.armed and 0 <= x < wide and 0 <= y < tall:
            act(self.shot.id, (int(x * self.shot.size[0] / wide), int(y * self.shot.size[1] / tall)))
