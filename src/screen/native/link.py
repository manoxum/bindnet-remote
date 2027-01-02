# Visor nativo de uma janela solta: a mesma conversa que a página tem com o agente (WebSocket em
# 127.0.0.1, com o segredo de uso único), sem navegador. Só usa a biblioteca padrão e o que o
# sistema traz para o GTK e o GStreamer. O endereço vem no ambiente, para não ficar à vista no `ps`.
import base64, json, os, socket, struct, sys, threading, time
from urllib.parse import unquote, urlsplit

try:
    import gi
    gi.require_version('Gtk', '4.0')
    gi.require_version('Gdk', '4.0')
    gi.require_version('Gst', '1.0')
    from gi.repository import Gdk, Gio, GLib, Gst, Gtk
    Gst.init(None)
    assert Gtk.init_check() and all(map(Gst.ElementFactory.find, ('appsrc', 'h264parse', 'vah264dec', 'gtk4paintablesink')))
except Exception:
    raise SystemExit(3)  # Falta alguma coisa: o agente abre o navegador.

VIEW, INFO, VIDEO, POINTER, LEAVE, BUTTON, SCROLL, KEY = 40, 42, 43, 45, 11, 13, 14, 15
CLIPBOARD, CLIPBOARD_REQUEST, RESIZE, LOCKED, DROP_KEY, DROP_SENT, UAC_REFUSE = 20, 21, 71, 125, 128, 129, 131
CROWD, PATH = 120, 132
UAC_SEEN, UAC_REPLY, UAC_LINK, UNLOCK_SEEN, UNLOCK_ASK = range(133, 138)

ADDRESS = urlsplit(os.environ.pop('BINDNET_VIEWER'))
WINDOW_KEY = os.environ.pop('BINDNET_WINDOW_KEY', '')
# MODE 'project': «Projetar neste monitor» — ecrã inteiro, sem barra, fixo no MONITOR escolhido.
SECRET, TITLE, MODE, MONITOR = (ADDRESS.fragment.split('/') + [''] * 4)[:4]
TITLE, MONITOR = unquote(TITLE) or 'Bindnet', unquote(MONITOR)


class Link:
    """O WebSocket, do lado de quem mostra."""

    def __init__(self):
        self.socket = socket.create_connection((ADDRESS.hostname, ADDRESS.port))
        self.socket.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.lock = threading.Lock()
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall((f'GET /{SECRET} HTTP/1.1\r\nHost: {ADDRESS.netloc}\r\nOrigin: http://{ADDRESS.netloc}\r\n'
                             f'Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n').encode())
        self.stream = self.socket.makefile('rb')
        if b' 101 ' not in self.stream.readline():
            raise OSError('o agente recusou a janela')
        while self.stream.readline() not in (b'\r\n', b''):
            pass

    def frame(self, opcode, data):
        mask, size = os.urandom(4), len(data)
        head = bytes([0x80 | opcode, 0x80 | size]) if size < 126 else struct.pack('>BBH', 0x80 | opcode, 0xfe, size)
        body = bytes(byte ^ mask[i % 4] for i, byte in enumerate(data))
        try:
            with self.lock:
                self.socket.sendall(head + mask + body)
        except OSError:
            pass

    def send(self, kind, data=b''):
        self.frame(2, bytes([kind]) + data)

    def view(self, width, height, fps, why=None):
        asked = {'width': width, 'height': height, 'fps': fps, 'audio': False, 'extend': False, 'pointer': True, 'why': why}
        self.send(VIEW, json.dumps(asked).encode())

    def exactly(self, size):
        data = self.stream.read(size)
        if len(data) != size:
            raise OSError('fim')
        return data

    def messages(self, late=lambda: None, seen=lambda: None):
        """Cada moldura do agente, até a ligação acabar. O servidor não as parte nem as mascara."""
        def silent():
            print('visor: nada de imagem em 5 s (janela parada ou captura sem imagens)', file=sys.stderr, flush=True)
            late()
        since, waiting = time.monotonic(), threading.Timer(5, silent)
        waiting.daemon = True
        waiting.start()
        try:
            while True:
                first, size = self.exactly(2)
                if size == 126:
                    size = struct.unpack('>H', self.exactly(2))[0]
                elif size == 127:
                    size = struct.unpack('>Q', self.exactly(8))[0]
                if size > 8 << 20:
                    return
                data = self.exactly(size)
                if first & 15 == 8:
                    return
                if first & 15 == 9:
                    self.frame(10, data)
                elif first & 15 == 2 and data:
                    if waiting and data[0] == VIDEO:
                        waiting.cancel()
                        waiting = None
                        print(f'visor: primeira imagem recebida ao fim de {time.monotonic() - since:.2f} s', file=sys.stderr, flush=True)
                        seen()
                    yield data[0], data[1:]
        except OSError:
            return
