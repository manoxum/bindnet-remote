# A janela: moldura do sistema, a imagem descodificada pela placa e o tamanho que acompanha a origem.
ASKS = 1.0  # s depois de mexer no tamanho em que o que o sistema fizer não conta como pedido


class Viewer(Notes):
    def __init__(self, app):
        self.link = Link()
        self.projecting = MODE == 'project'
        self.window = Gtk.ApplicationWindow(application=app, title=TITLE, decorated=not self.projecting)
        self.pipeline = Gst.parse_launch(
            'appsrc name=in is-live=true format=time do-timestamp=true caps=video/x-h264,stream-format=byte-stream,alignment=au '
            '! h264parse ! vah264dec compliance=flexible ! gtk4paintablesink name=out sync=false')
        self.source = self.pipeline.get_by_name('in')
        self.picture = Gtk.Picture(paintable=self.pipeline.get_by_name('out').get_property('paintable'), focusable=True)
        self.note = Gtk.Label(wrap=True, halign=Gtk.Align.CENTER, valign=Gtk.Align.END, margin_bottom=16, visible=False)
        self.note.add_css_class('osd')
        overlay = Gtk.Overlay(child=self.picture)
        overlay.add_overlay(self.note)
        self.window.set_child(overlay)
        self.input = Input(self.link, self.window, self.picture, lambda text, gone=0: GLib.idle_add(self.say, text, gone))
        self.waiting, self.last, self.fps, self.asked = True, 0, 60, 0.0
        self.size, self.expected, self.settling, self.clearing = None, None, 0, 0
        monitors = Gdk.Display.get_default().get_monitors()
        screen = self.find_monitor(monitors) if self.projecting else monitors.get_item(0)
        box, scale = screen.get_geometry(), screen.get_scale_factor()
        self.wide = min(1920, box.width * scale)
        self.tall = round(self.wide * box.height / box.width)
        self.screen = box.width, box.height
        if not self.projecting:
            for name in ('default-width', 'default-height', 'maximized', 'fullscreened'):
                self.window.connect(f'notify::{name}', lambda *_: self.resized())
        bus = self.pipeline.get_bus()
        bus.add_signal_watch()
        bus.connect('message::error', lambda _bus, message: self.broke(message.parse_error()[0].message))
        self.pipeline.set_state(Gst.State.PLAYING)
        if self.projecting:
            self.window.fullscreen_on_monitor(screen)
        else:
            self.window.set_default_size(960, 600)
        self.window.present()
        self.link.view(self.wide, self.tall, self.fps)
        threading.Thread(target=self.receive, daemon=True).start()

    def find_monitor(self, monitors):
        """O monitor escolhido na grelha, pelo nome que o GNOME lhe dá; sem ele, o principal."""
        return next((monitor for monitor in monitors if monitor.get_connector() == MONITOR), monitors.get_item(0))

    def receive(self):
        for kind, data in self.link.messages(lambda: GLib.idle_add(self.late), lambda: GLib.idle_add(self.seen)):
            if kind == VIDEO and len(data) > 9:
                self.video(data[0] & 1, struct.unpack_from('>Q', data, 1)[0], data[9:])
            else:
                GLib.idle_add(self.message, kind, data)
        GLib.idle_add(self.window.close)

    def video(self, key, number, unit):
        # Ao mudar de canal pode chegar uma imagem já ultrapassada.
        if not key and (self.waiting or number <= self.last):
            return
        self.waiting, self.last = False, number
        # Uma fila de dois segundos quer dizer que este computador não acompanha.
        if self.source.get_property('current-level-buffers') > 120:
            self.waiting, self.fps = True, max(15, self.fps // 2)
            GLib.idle_add(self.again, 'atraso')
            return
        self.source.emit('push-buffer', Gst.Buffer.new_wrapped(unit))

    def again(self, why):
        now = GLib.get_monotonic_time() / 1e6
        if now - self.asked < 4:
            return
        self.asked, self.waiting = now, True
        self.link.view(self.wide, self.tall, self.fps, why)

    def broke(self, why):
        self.say(f'A imagem parou: {why}', 0)
        self.pipeline.set_state(Gst.State.NULL)
        self.pipeline.set_state(Gst.State.PLAYING)
        self.again('erro ' + why)

    def message(self, kind, data):
        if kind == INFO:
            info = json.loads(data)
            if info.get('close'):
                self.window.close()
            elif info.get('icon'):
                show_icon(self.window, info['icon'])
            elif info.get('cursor'):
                self.picture.set_cursor(Gdk.Cursor.new_from_name(info['cursor'], None))
            elif info.get('error'):
                self.say(info['error'], info.get('gone', 0))
            elif info.get('width') and info.get('height'):
                self.say('', 0)
                self.follow(info['width'], info['height'])
        elif kind == DROP_KEY:
            self.input.key = data.decode()
        elif kind == DROP_SENT and data:
            self.say(f'A enviar… {data[0]}%', 0)
        elif kind == LOCKED and data:
            self.say('O outro computador pede o PIN ou a senha: abra «Ver ecrã».' if data[0] else '', 0)

    def follow(self, width, height):
        """A janela toma o tamanho da de origem, sem passar do ecrã daqui."""
        if self.projecting or (width, height) == self.size or self.window.is_maximized() or self.window.is_fullscreen():
            return
        self.size = width, height
        scale = self.window.get_scale_factor()
        fit = min(1 / scale, 0.9 * self.screen[0] / width, 0.85 * self.screen[1] / height)
        bar = max(0, self.window.get_height() - self.picture.get_height())
        self.hush()
        self.window.set_default_size(round(width * fit), round(height * fit) + bar)

    def hush(self):
        """O que mudar agora foi este programa que pediu: espera-se e toma-se nota."""
        self.expected = None
        if self.settling:
            GLib.source_remove(self.settling)
        self.settling = GLib.timeout_add(int(ASKS * 1000), self.settled)

    def content(self):
        return self.picture.get_width(), self.picture.get_height()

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
        return False


app = Gtk.Application(application_id=None, flags=Gio.ApplicationFlags.NON_UNIQUE)
app.connect('activate', lambda app: setattr(app, 'viewer', Viewer(app)))
app.run([])
